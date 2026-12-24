//! The custom properties of the whole tree: what each is given as a value and
//! where, and which names nothing in it says. `style-literals` reads one file
//! at a time, but a token is defined in another, so this is built from every
//! file the walk found: one that is excluded, a test's, or outside `--changed`
//! still defines what it defines. Built once, the first time a check asks.
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::OnceLock;

use super::documents::is_markdown;
use super::glob::matches_any;
use super::parallel;
use super::reading::{MAX_BYTES, PARSE_BUDGET, read_small};
use crate::lang::styles::{Styles, camel};
use crate::lang::stylesheet::embedded::{Embedded, Reach};
use crate::lang::stylesheet::imports::imported;
use crate::lang::stylesheet::names::{self, Names, tokens_read, uses};
use crate::lang::stylesheet::{self, Declaration, parts};
use crate::lang::{pack_of, parse};

mod sheets;
pub mod values;
use sheets::Sheets;
use values::{Group, group, normal};

/// Where the tree's files are, to be read when a check first asks.
pub struct Properties<'a> {
    root: &'a Path,
    /// `Ctx::tree`.
    tree: &'a [String],
    /// The files of a commit's tree, when that is what is judged.
    memory: Option<&'a BTreeMap<String, Vec<u8>>>,
    /// The config's `tests`: a fixture's token is defined, and is no token of
    /// the product to suggest.
    pub tests: &'a [String],
    /// The config's `exclude` and `tooling`: a sheet one of these files
    /// brings in is not one the product's styles run with.
    pub aside: [&'a [String]; 2],
    workers: usize,
    index: OnceLock<Index>,
}

impl<'a> Properties<'a> {
    pub fn new(
        root: &'a Path,
        tree: &'a [String],
        memory: Option<&'a BTreeMap<String, Vec<u8>>>,
        workers: usize,
    ) -> Properties<'a> {
        Properties { root, tree, memory, tests: &[], aside: [&[], &[]], workers, index: OnceLock::new() }
    }

    pub fn index(&self) -> &Index {
        self.index.get_or_init(|| {
            let aside = |rel: &str| self.aside.iter().any(|globs| matches_any(rel, globs));
            let read = |rel: &String| Facts::of(rel, self.text(rel), matches_any(rel, self.tests), aside(rel));
            Index::of(self.tree, parallel::map(self.tree, 32, self.workers, read))
        })
    }

    fn text(&self, rel: &str) -> Option<String> {
        match self.memory {
            Some(blobs) => {
                blobs.get(rel).filter(|b| b.len() as u64 <= MAX_BYTES).and_then(|b| String::from_utf8(b.clone()).ok())
            }
            None => read_small(self.root, rel),
        }
    }
}

/// What one file says of custom properties.
#[derive(Default)]
struct Facts {
    rel: String,
    names: Names,
    /// What its styles declare custom properties as, by where each can be read.
    defined: BTreeMap<Reach, Vec<Declaration>>,
    /// Each token its styles read, by what the property is for.
    used: Vec<(String, Group)>,
    imports: Vec<String>,
    /// The name its manifest gives a package.
    package: Option<String>,
    /// A sheet that could not be read, so what it defines is not known.
    unread: bool,
}

impl Facts {
    fn of(rel: &str, text: Option<String>, is_test: bool, aside: bool) -> Facts {
        let mut facts = Facts { rel: rel.to_owned(), ..Facts::default() };
        // Tidemark's own files name the tokens it reported: a baseline that
        // recorded one would otherwise define it.
        if rel.split('/').any(|part| part == ".tidemark") {
            return facts;
        }
        let Some(text) = text else {
            facts.unread = sheets::is_sheet(rel);
            return facts;
        };
        facts.names = names::names(&text);
        // A document or a test may name a token; neither is where the product reads one.
        if is_test || is_markdown(rel) {
            facts.names.read.clear();
            facts.names.built.remove("--");
            // `--ink` + a word is how a document writes, not a name being built.
            if is_markdown(rel) {
                let whole = std::mem::take(&mut facts.names.built);
                facts.names.named.extend(whole);
            }
            return facts;
        }
        if !aside {
            facts.imports = imported(&text).into_iter().map(str::to_owned).collect();
        }
        if rel.rsplit('/').next() == Some("package.json") {
            let manifest: Option<serde_json::Value> = serde_json::from_str(&text).ok();
            facts.package = manifest.and_then(|m| Some(m.get("name")?.as_str()?.to_owned())).or(Some(String::new()));
        }
        let mut use_of = |property: &str, value: &str| {
            if let Some(group) = group(&camel(property)) {
                // `calc(var(--bar) + 8px)` is given to the property, not `--bar`.
                let whole = parts(value).into_iter().filter(|p| p.starts_with("var("));
                facts.used.extend(whole.filter_map(|p| Some((tokens_read(p).first()?.to_string(), group))));
            }
        };
        // A component is a stylesheet and code: its scripts may hold CSS too.
        let embedded = embedded(rel, &text, &facts.names);
        if stylesheet::is_stylesheet(rel) {
            let sheet = stylesheet::read(rel, &text);
            let scripts = embedded.iter().flat_map(|e| &e.declarations);
            sheet.declarations.iter().chain(scripts).for_each(|d| use_of(&d.property, &d.value));
            facts.define(reach_of(rel), sheet.declarations);
        } else {
            uses(&text).into_iter().for_each(|(property, value)| use_of(property, value));
        }
        embedded.into_iter().for_each(|e| facts.define(e.reach, e.declarations));
        facts
    }

    fn define(&mut self, reach: Reach, declared: Vec<Declaration>) {
        let properties = declared.into_iter().filter(|d| d.property.starts_with("--"));
        self.defined.entry(reach).or_default().extend(properties);
    }

    fn defined(&self, reach: Reach) -> &[Declaration] {
        self.defined.get(&reach).map_or(&[], Vec::as_slice)
    }
}

/// Where what a stylesheet defines can be read.
fn reach_of(rel: &str) -> Reach {
    match (stylesheet::is_page(rel), stylesheet::is_markup(rel)) {
        (true, _) => Reach::Page,
        (false, true) => Reach::File,
        (false, false) => Reach::Package,
    }
}

/// The CSS in the strings of the code at `rel`, parsed again only where there
/// may be a definition to find.
fn embedded(rel: &str, text: &str, names: &Names) -> Vec<Embedded> {
    let pack = pack_of(rel).and_then(|pack| Some((pack, pack.caps.styles?)));
    let holds = |styles: &Styles| !names.named.is_empty() && (styles.may_hold_sheets)(text);
    let Some((pack, styles)) = pack.filter(|(_, styles)| holds(styles)) else { return Vec::new() };
    parse(pack, rel, text, PARSE_BUDGET).tree.map(|tree| (styles.sheets)(&tree, text)).unwrap_or_default()
}

/// A token a value could have come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub name: String,
    /// Another rule gives it another value: a theme, or a component.
    pub changes: bool,
}

/// How many of a family's tokens the tree must define before one it does not
/// is taken for a mistake, and how many for each it does not.
const FAMILY: usize = 4;

#[derive(Default)]
pub struct Index {
    named: BTreeSet<String>,
    built: BTreeSet<String>,
    /// Every token a style or code of the product reads.
    read: BTreeSet<String>,
    /// Each family of tokens read: how many the tree defines, and does not.
    families: BTreeMap<String, (usize, usize)>,
    /// A stylesheet is brought in that the tree does not hold.
    outside: bool,
    /// The folders with a `package.json`.
    packages: BTreeSet<String>,
    /// Of each package, and of each component with tokens of its own.
    scales: BTreeMap<String, Scale>,
    /// Of each page: an `.html` file, or the HTML in a file of code.
    pages: BTreeMap<String, Scale>,
    used: BTreeMap<String, BTreeMap<Group, usize>>,
}

impl Index {
    fn of(tree: &[String], all: Vec<Facts>) -> Index {
        let mut index = Index::default();
        let sheets = Sheets::new(tree, all.iter().filter_map(|f| f.package.clone()).collect());
        index.outside = all.iter().any(|f| f.unread || f.imports.iter().any(|i| !sheets.hold(i)));
        let manifests = all.iter().filter(|f| f.package.is_some());
        index.packages = manifests.map(|f| folder(&f.rel).to_owned()).collect();
        (index.scales, index.pages) = index.scales_of(&all);
        for facts in all {
            index.named.extend(facts.names.named);
            index.built.extend(facts.names.built);
            index.read.extend(facts.names.read);
            for (token, group) in facts.used {
                *index.used.entry(token).or_default().entry(group).or_default() += 1;
            }
        }
        index.families = index.families_read();
        index
    }

    fn families_read(&self) -> BTreeMap<String, (usize, usize)> {
        let mut families: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        for token in &self.read {
            let (defined, missing) = families.entry(family(token).to_owned()).or_default();
            *(if self.defines(token) { defined } else { missing }) += 1;
        }
        families
    }

    /// Whether anything in the tree names `token` other than to read it, or
    /// builds a name it could be.
    pub fn defines(&self, token: &str) -> bool {
        self.named.contains(token) || self.built.iter().any(|b| token.starts_with(b.as_str()))
    }

    /// Whether `token`, which the tree does not define, may come from outside
    /// it: a stylesheet is brought in that is not here to be read, or the
    /// token is not one of a family the tree defines itself. Who supplies
    /// tokens gives them a prefix (`--theme-*`), so a repository that defines
    /// nearly all of a prefix's tokens is the one that supplies them.
    pub fn may_be_supplied(&self, token: &str) -> bool {
        let (defined, missing) = self.families.get(family(token)).copied().unwrap_or_default();
        self.outside || defined < FAMILY || defined < missing * FAMILY
    }

    /// The tokens in reach of the file `rel` whose value is `part`, and that
    /// styles read for what `property` is for, the most read first. A colour
    /// that nothing reads yet has only its value to go by. A `page` has its own alone.
    pub fn tokens_for(&self, rel: &str, page: bool, property: &str, part: &str) -> Vec<Token> {
        let (Some(value), Some(group)) = (normal(part), group(property)) else { return Vec::new() };
        let scale = match page {
            true => self.pages.get(rel),
            false => self.scales.get(rel).or_else(|| self.scales.get(self.package_of(rel))),
        };
        let Some(tokens) = scale.and_then(|s| s.get(&value)) else { return Vec::new() };
        let times = |t: &Token| self.used.get(&t.name).and_then(|g| g.get(&group)).copied().unwrap_or(0);
        let colour = value.starts_with(['#', 'h']);
        let fits = |t: &&Token| match times(t) {
            0 => colour && !self.read.contains(&t.name),
            // A size that a rule changes is one place's layout, not a step on a scale.
            _ => colour || !t.changes,
        };
        let mut out: Vec<Token> = tokens.iter().filter(fits).cloned().collect();
        out.sort_by(|a, b| times(b).cmp(&times(a)).then_with(|| a.name.cmp(&b.name)));
        out
    }

    /// The nearest folder above `rel` with a `package.json`; its own without
    /// one, as nothing then says which files run together.
    fn package_of<'r>(&self, rel: &'r str) -> &'r str {
        let mut dir = folder(rel);
        while !self.packages.contains(dir) {
            if dir.is_empty() {
                return folder(rel);
            }
            dir = folder(dir);
        }
        dir
    }

    /// The tokens each package and component, and each page, can take a value
    /// from: those it defines, and those it reads that others define. One it
    /// does neither with may not be there when it runs.
    fn scales_of(&self, all: &[Facts]) -> (BTreeMap<String, Scale>, BTreeMap<String, Scale>) {
        let mut shared = Definitions::new();
        let mut packages: BTreeMap<&str, Definitions> = BTreeMap::new();
        let mut reads: BTreeMap<&str, BTreeSet<&String>> = BTreeMap::new();
        for facts in all.iter().filter(|f| !stylesheet::is_page(&f.rel)) {
            let package = self.package_of(&facts.rel);
            reads.entry(package).or_default().extend(&facts.names.read);
            define(&mut shared, facts.defined(Reach::Package));
            define(packages.entry(package).or_default(), facts.defined(Reach::Package));
        }
        reads.into_iter().for_each(|(package, read)| borrow(packages.entry(package).or_default(), &shared, read));
        // A component has its own beside its package's, and a page has none of the package's.
        let components = all.iter().filter(|f| !f.defined(Reach::File).is_empty());
        let package = |f: &Facts| packages.get(self.package_of(&f.rel)).cloned().unwrap_or_default();
        let mut scales: BTreeMap<_, _> =
            components.map(|f| (f.rel.clone(), own(f, Reach::File, package(f), &shared))).collect();
        let pages = all.iter().filter(|f| stylesheet::is_page(&f.rel) || !f.defined(Reach::Page).is_empty());
        let pages = pages.map(|f| (f.rel.clone(), own(f, Reach::Page, Definitions::new(), &shared))).collect();
        scales.extend(packages.iter().map(|(package, mine)| ((*package).to_owned(), scale(mine))));
        (scales, pages)
    }
}

/// Value → the tokens that have it.
type Scale = BTreeMap<String, Vec<Token>>;

/// Token → each declaration of it.
type Definitions<'d> = BTreeMap<&'d str, Vec<&'d Declaration>>;

fn define<'d>(to: &mut Definitions<'d>, declared: &'d [Declaration]) {
    for d in declared {
        to.entry(&d.property).or_default().push(d);
    }
}

/// The `shared` definitions of the tokens in `read` that `to` has none of.
fn borrow<'d>(to: &mut Definitions<'d>, shared: &Definitions<'d>, read: impl IntoIterator<Item = &'d String>) {
    for token in read {
        if let Some(definitions) = shared.get(token.as_str()) {
            to.entry(token).or_insert_with(|| definitions.clone());
        }
    }
}

/// Value → the tokens that have it before a theme or a component changes them.
fn scale(definitions: &Definitions) -> Scale {
    let mut out = Scale::new();
    for (name, declared) in definitions {
        let base: BTreeSet<Option<String>> =
            declared.iter().filter(|d| d.base).map(|d| resolved(&d.value, definitions)).collect();
        // Two values for the whole page, or one that is no single value: which it has is not known.
        let [Some(value)] = base.iter().collect::<Vec<_>>()[..] else { continue };
        let changes = declared.iter().any(|d| resolved(&d.value, definitions).as_ref() != Some(value));
        out.entry(value.clone()).or_default().push(Token { name: (*name).to_owned(), changes });
    }
    out
}

/// What one file's own styles can read: what it defines with that `reach`, over `mine`.
fn own<'d>(file: &'d Facts, reach: Reach, mut mine: Definitions<'d>, shared: &Definitions<'d>) -> Scale {
    define(&mut mine, file.defined(reach));
    borrow(&mut mine, shared, &file.names.read);
    scale(&mine)
}

/// How many names a token may go through to its value; one that goes on is a circle.
const ALIASES: usize = 8;

/// `value` in one spelling, through the token it is another name for
/// (`--accent: var(--blue-6)`).
fn resolved(value: &str, definitions: &Definitions) -> Option<String> {
    let mut value = value;
    for _ in 0..ALIASES {
        let alias = value.strip_prefix("var(").and_then(|v| v.strip_suffix(')')).map(str::trim);
        let Some(alias) = alias else { return normal(value) };
        value = definitions.get(alias)?.iter().find(|d| d.base).map(|d| d.value.as_str())?;
    }
    None
}

/// `--theme-` of `--theme-bg`; `--` of a name with no prefix, `--ink`.
fn family(token: &str) -> &str {
    let name = token.get(2..).unwrap_or_default();
    token.get(..name.find('-').map_or(2, |i| i + 3)).unwrap_or(token)
}

fn folder(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(dir, _)| dir)
}

#[cfg(test)]
mod tests;
