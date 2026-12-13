//! `doc-links` (#148). A relative link in a Markdown document to a file the
//! tree does not have, or to a heading its target does not have. A reader
//! who follows it lands nowhere; an agent that follows it reads nothing and
//! guesses.
//!
//! What is judged: a link or image whose target is a path, resolved from the
//! document's folder (`/x` from the root, as GitHub resolves it), and its
//! `#anchor` against the target's headings as GitHub makes their ids, and
//! against the `id`s and `name`s its HTML gives. What is not: a URL, a mail
//! link, a template's placeholder, a path under a submodule, a documentation
//! site's extensionless link to a page some folder has, a link in an archived
//! spec change (archiving moved it), and an anchor
//! into a file that is not Markdown (`a.rs#L10` is a line, not a heading).
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::context::{Ctx, DocFile};
use super::decision_claims::claims::normal;
use super::decision_claims::manifests::Known;
use super::documents::is_markdown;
use super::fields::{Problems, list};
use super::finding::{Finding, Severity};
use super::glob::matches_any;
use super::{Check, Output};
use crate::lang::markdown::{Document, Link};

#[cfg(test)]
mod tests;

pub struct DocLinks;

const ID: &str = "doc-links";
const IGNORE: &str = "ignore";
const IMAGES: &str = "images";
const OPENSPEC_ARCHIVE: &str = "**/changes/archive/**";

impl Check for DocLinks {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Links in documents lead somewhere"
    }
    fn description(&self) -> &'static str {
        "A relative link or image in a Markdown document whose file the tree does not have, or whose #anchor its target has no heading for."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::NoSource
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        let mut problems = Problems::default();
        problems.unknown(settings, &[IGNORE, IMAGES], "");
        problems.strings(settings, IGNORE, "");
        if settings.get(IMAGES).is_some_and(|v| !v.is_boolean()) {
            return Err(format!("{IMAGES}: must be true or false"));
        }
        problems.into_result(())
    }
    fn settings(&self) -> Value {
        serde_json::json!({
            IGNORE: list("Globs of Markdown files whose links are not judged: archives, vendored packages, fixtures (default none)."),
            IMAGES: { "type": "boolean", "description": "Whether an image whose file is missing is a finding (default true). Off for a repository whose screenshots are kept out of git on purpose." },
        })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let ignore: Vec<String> = settings
            .get(IGNORE)
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
            .unwrap_or_default();
        let images = settings.get(IMAGES).and_then(Value::as_bool).unwrap_or(true);
        let docs: BTreeMap<&str, &DocFile> = ctx.markdown.iter().map(|d| (d.rel.as_str(), d)).collect();
        let known = Known::read(ctx, &[]);
        let mut anchors: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
        let mut out = Vec::new();
        // An archived change is history: archiving moved it, and its links with it.
        // With no `documents.changes`, OpenSpec's layout says where the archive is.
        let archived = |rel: &str| match &ctx.documents.changes {
            Some(changes) => changes.change_of(rel).is_some_and(|c| c.archived),
            None => matches_any(rel, &[OPENSPEC_ARCHIVE.to_owned()]),
        };
        for file in ctx.markdown.iter().filter(|d| !matches_any(&d.rel, &ignore) && !archived(&d.rel)) {
            let mut keys = BTreeSet::new();
            for link in file.doc().links().filter(|l| images || !l.image) {
                let Some(found) = judge(&file.rel, link, &known, &docs, &mut anchors) else { continue };
                if keys.insert(found.key.clone()) {
                    out.push(Output::Finding(found));
                }
            }
        }
        out
    }
}

/// A finding for a link that leads nowhere.
fn judge<'d>(
    rel: &str,
    link: &Link,
    known: &Known,
    docs: &BTreeMap<&'d str, &'d DocFile>,
    anchors: &mut BTreeMap<&'d str, BTreeSet<String>>,
) -> Option<Finding> {
    let (path, anchor) = target(rel, &link.target)?;
    let file = path.as_deref().unwrap_or(rel);
    if path.as_ref().is_some_and(|p| !leads_somewhere(p, &link.target, known)) {
        let (rule, what) = if link.image { ("missing-image", "image") } else { ("missing-file", "link") };
        let message = format!("The {what} to `{}` leads to no file in the tree.", link.target);
        return Some(Finding::new(ID, rule, Severity::Low, rel, link.line, &format!("{rule}:{file}"), &message));
    }
    let anchor = anchor.filter(|a| !a.is_empty() && is_markdown(file))?;
    let (key, doc) = docs.get_key_value(file)?;
    let ids = anchors.entry(key).or_insert_with(|| ids(doc.doc(), &doc.text));
    if ids.contains(&anchor.to_lowercase()) {
        return None;
    }
    let message = format!("The link to `{}` names a heading `{file}` does not have.", link.target);
    let finding_key = format!("missing-anchor:{file}#{anchor}");
    Some(Finding::new(ID, "missing-anchor", Severity::Low, rel, link.line, &finding_key, &message))
}

/// Whether the tree has the target. A documentation site (Docusaurus,
/// VitePress) writes `/api/status` for `api/status.md` under its own root,
/// which this reader does not know: such a link holds if some folder has it.
fn leads_somewhere(path: &str, raw: &str, known: &Known) -> bool {
    if known.paths.contains(path) || known.unlisted(path) {
        return true;
    }
    let bare = !path.rsplit('/').next().unwrap_or(path).contains('.');
    let site = |p: &str| ["md", "mdx"].iter().any(|ext| known.tails.contains(&format!("{p}.{ext}")));
    bare && (site(path) || (raw.starts_with('/') && known.tails.contains(path)))
}

/// A link's target as a path from the root (None: this document) and its
/// anchor; None when the target is not a path in this repository.
fn target(rel: &str, raw: &str) -> Option<(Option<String>, Option<String>)> {
    let raw = raw.trim();
    if !is_path(raw) {
        return None;
    }
    let (path, anchor) = match raw.split_once('#') {
        Some((path, anchor)) => (path, Some(anchor.to_owned())),
        None => (raw, None),
    };
    let path = path.split('?').next().unwrap_or(path).replace("%20", " ");
    if path.is_empty() {
        return Some((None, anchor));
    }
    let dir = rel.rsplit_once('/').map_or("", |(dir, _)| dir);
    let resolved = match path.strip_prefix('/') {
        Some(from_root) => normal(from_root, ""),
        None => normal(&path, dir),
    }?;
    Some((Some(resolved), anchor))
}

/// A target that names a path here: not a URL, a mail address (`<a@b.c>`
/// is an autolink written without `mailto:`), or a template's placeholder.
fn is_path(raw: &str) -> bool {
    let scheme = raw.split_once(':').is_some_and(|(head, _)| !head.contains('/'));
    let mail = raw.contains('@') && !raw.contains('/');
    let elsewhere = scheme || mail || raw.starts_with("//");
    !elsewhere && !raw.is_empty() && !raw.contains(['{', '}', '<', '>', '$'])
}

/// The ids a document's headings get on GitHub, and those its HTML gives.
fn ids(doc: &Document, text: &str) -> BTreeSet<String> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut out = html_ids(text);
    for heading in doc.headings() {
        let base = slug(&heading.plain);
        let n = seen.entry(base.clone()).or_insert(0);
        out.insert(if *n == 0 { base.clone() } else { format!("{base}-{n}") });
        *n += 1;
    }
    out
}

/// `id="x"` and `name="x"` anywhere in the text: an anchor written by hand.
fn html_ids(text: &str) -> BTreeSet<String> {
    let attributes = [("id=", '"'), ("name=", '"'), ("id=", '\''), ("name=", '\'')];
    let value = |(attr, quote): (&str, char)| {
        let opener = format!("{attr}{quote}");
        let found: Vec<String> = text
            .match_indices(&opener)
            .filter_map(|(at, _)| text.get(at + opener.len()..)?.split(quote).next().map(str::to_lowercase))
            .collect();
        found
    };
    attributes.into_iter().flat_map(value).collect()
}

/// GitHub's heading id: lower case, letters, digits, `-` and `_` kept,
/// each space a `-`, everything else dropped.
pub fn slug(heading: &str) -> String {
    heading
        .trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
            _ => None,
        })
        .collect()
}
