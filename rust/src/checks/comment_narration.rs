//! `comment-narration` (#82): comments that tell how the code got here, or
//! argue for a change, instead of saying why the code is as it is. They are
//! true the day they are written and mislead once the next change lands; the
//! history they hold is in git already.
//!
//!   history  a change verb beside one of our own issue numbers or a date
//!            ("no longer retries since #412", "moved here 2026-10-03"), or
//!            narration that needs neither ("this used to await …",
//!            "instead of the old parser");
//!   ticket   an issue number as the reason: "per #N", "because of #N",
//!            "due to #N", with no reason of its own beside it;
//!   defence  "deliberately", "on purpose", "never change …" with no reason:
//!            an argument against an alternative the reader was not weighing.
//!
//! A reference or a "deliberately" that carries its reason — `#N: the queue
//! drains first`, "deliberately, because …", or a next sentence that says why
//! — is a "why" with its source (#131), not narration.
//!
//! One instance is often a good "why", so a file is counted, not a line: past
//! `allow` sentences of one kind it gets one finding, whose measure is the
//! count, and the baseline ratchets that. Sentences naming an upstream bug
//! (`owner/repo#N`, a URL, "upstream") and licence headers are not counted.
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};

use super::context::{Ctx, SourceFile};
use super::fields::integer;
use super::finding::{Finding, Severity};
use super::size::{Setting, limit, line_of, validate_settings};
use super::{Check, Output};
use crate::lang::Span;

pub struct CommentNarration;

const ALLOW: (&str, u64) = ("allow", 1);

impl Check for CommentNarration {
    fn id(&self) -> &'static str {
        "comment-narration"
    }
    fn title(&self) -> &'static str {
        "Comments say why the code is so, not how it got here"
    }
    fn description(&self) -> &'static str {
        "Comments that narrate history, cite an issue as the reason, or defend a decision — counted per file."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[])
    }
    fn per_file(&self) -> bool {
        true
    }
    fn by_chunk(&self) -> bool {
        true
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        validate_settings(settings, &[(ALLOW.0, Setting::Limit)])
    }
    fn settings(&self) -> Value {
        let allow = "Sentences of one kind a file may have before it is counted (default 1).";
        serde_json::json!({ "allow": integer(1, allow) })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let allow = limit(settings, ALLOW);
        ctx.files.iter().flat_map(|f| findings(f, allow)).map(Output::Finding).collect()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kind {
    History,
    Ticket,
    Defence,
}

const KINDS: [Kind; 3] = [Kind::History, Kind::Ticket, Kind::Defence];

impl Kind {
    fn id(self) -> &'static str {
        match self {
            Kind::History => "history",
            Kind::Ticket => "ticket",
            Kind::Defence => "defence",
        }
    }
    fn advice(self) -> &'static str {
        match self {
            Kind::History => "say what holds now; the history is in git",
            Kind::Ticket => "say the reason itself; an issue number makes the reader leave the code",
            Kind::Defence => "keep the constraint, drop the argument with the reviewer",
        }
    }
}

/// Case-insensitive; a pattern that does not compile matches nothing (a test
/// compiles every one).
fn re(src: &str) -> Option<Regex> {
    Regex::new(&format!("(?i){src}")).ok()
}

/// One of our own issues, or a date: what pins a sentence to a moment.
/// `owner/repo#N`, a URL's `#fragment` and `&#NN;` are not ours.
pub(super) static ANCHOR: LazyLock<Option<Regex>> =
    LazyLock::new(|| re(r"(?:^|[^\w/#&])#\d+\b|\bGH-\d+\b|\b(?:19|20)\d\d-[01]\d-[0-3]\d\b"));
/// A change told as an event: the verb opens the sentence ("Moved here …"),
/// follows was/were/been/we, or is "no longer" / "we now". A verb in the
/// middle of a description ("the files changed since") is not one.
pub(super) static CHANGE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let verbs =
        "changed|replaced|removed|moved|renamed|rewrote|rewritten|dropped|reverted|switched|introduced|added|fixed";
    re(&format!(
        r"\bno longer\b|\b(?:we|it|this) now\b|^(?:{verbs})\b|\b(?:was|were|been|got|we)\s+(?:\w+ly\s+)?(?:{verbs})\b"
    ))
});
/// What holds now, worded like a change: "as it now is", "would no longer
/// fit". Taken out before `CHANGE` is asked.
static PRESENT: LazyLock<Option<Regex>> = LazyLock::new(|| {
    re(r"\bas (?:it|this|they) now (?:is|are|stands?)\b|\b(?:would|could|can|will|may|might|must|should)\s+no longer\b")
});
pub(super) static NARRATION: LazyLock<Option<Regex>> = LazyLock::new(|| {
    re(
        r"\b(?:it|this|we|that|they|which|code)\s+(?:used to|previously|formerly)\b|\bused to be\b|\binstead of the old\b|^it did not\b",
    )
});
pub(super) static TICKET: LazyLock<Option<Regex>> = LazyLock::new(|| re(r"\b(?:per|because of|due to)\s+#\d+\b"));
/// "Never change …" orders the reader only as an imperative; "a move must
/// never change what it means" states an invariant.
pub(super) static DEFENCE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    re(
        r"\b(?:deliberately|on purpose|intentionally|purposely|purposefully)\b|(?:^|;\s*)(?:do not|don't|never)\s+(?:change|remove|touch|revert|delete|simplify)\b",
    )
});
/// A reason given in the sentence itself: an explanation after a colon or
/// dash, or a causal word.
pub(super) static REASON: LazyLock<Option<Regex>> = LazyLock::new(|| {
    re(r":(?:\s|$)|\s(?:—|–|--?)\s|\b(?:because|so|since|otherwise|lest|rather than|which would|or else)\b")
});
/// An upstream bug is a constraint outside the code, not our history.
pub(super) static UPSTREAM: LazyLock<Option<Regex>> =
    LazyLock::new(|| re(r"[\w.-]+/[\w.-]+#\d+|https?://|\bupstream\b"));
static LICENCE: LazyLock<Option<Regex>> = LazyLock::new(|| re(r"copyright|licen[cs]e|\bspdx\b|©|\(c\)\s*\d"));

fn hit(pattern: &LazyLock<Option<Regex>>, text: &str) -> bool {
    pattern.as_ref().is_some_and(|r| r.is_match(text))
}

/// `code` in a comment names a thing; its words are not the comment's prose.
static CODE: LazyLock<Option<Regex>> = LazyLock::new(|| re(r"`[^`]*`"));

/// The kinds a sentence of comment prose is.
pub(super) fn kinds(sentence: &str) -> Vec<Kind> {
    let prose = CODE.as_ref().map(|r| r.replace_all(sentence, "_")).unwrap_or_default();
    let sentence: &str = if prose.is_empty() { sentence } else { &prose };
    if hit(&UPSTREAM, sentence) {
        return Vec::new();
    }
    let present = PRESENT.as_ref().map(|r| r.replace_all(sentence, "_")).unwrap_or_default();
    let history = hit(&NARRATION, sentence) || (hit(&CHANGE, &present) && hit(&ANCHOR, sentence));
    // "because of #12" is the ticket itself, not a reason beside it.
    let rest = TICKET.as_ref().map(|r| r.replace_all(sentence, "_")).unwrap_or_default();
    let reasoned = hit(&REASON, &rest);
    let found = [history, hit(&TICKET, sentence) && !reasoned, hit(&DEFENCE, sentence) && !reasoned];
    KINDS.iter().zip(found).filter(|(_, f)| *f).map(|(k, _)| *k).collect()
}

/// What opens a comment line before its prose: `//`, `#`, `/*`, ` * `, `#=`, `//!`.
const OPENERS: &[char] = &['/', '*', '#', '=', '-', '!'];

fn prose(line: &str) -> &str {
    let body = line.trim().trim_start_matches(OPENERS).trim_start();
    ["*/", "=#"].iter().fold(body, |b, close| b.trim_end_matches(close).trim_end())
}

/// A sentence and the 0-based row it starts on.
type Sentence = (usize, String);

/// Comments on consecutive lines read as one block: a sentence wraps across
/// `//` lines, and a licence header is judged whole.
fn blocks(spans: &[Span]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (i, span) in spans.iter().enumerate() {
        let joins = out
            .last()
            .and_then(|(_, last)| spans.get(*last))
            .is_some_and(|prev| span.start_line == prev.end_line.saturating_add(1) || span.start_line == prev.end_line);
        match out.last_mut() {
            Some(block) if joins => block.1 = i,
            _ => out.push((i, i)),
        }
    }
    out
}

fn sentences(file: &SourceFile, spans: &[Span]) -> Vec<Sentence> {
    let mut out = Vec::new();
    let mut current: Option<Sentence> = None;
    for span in spans {
        let text = file.text.get(span.start_byte..span.end_byte).unwrap_or_default();
        for (i, line) in text.split('\n').enumerate() {
            let words = prose(line);
            if words.is_empty() {
                out.extend(current.take());
                continue;
            }
            let row = span.start_line.saturating_add(i);
            for (piece, ends) in pieces(words) {
                let sentence = current.get_or_insert_with(|| (row, String::new()));
                if !sentence.1.is_empty() {
                    sentence.1.push(' ');
                }
                sentence.1.push_str(piece);
                if ends {
                    out.extend(current.take());
                }
            }
        }
    }
    out.extend(current);
    out
}

/// A line cut where a sentence ends (`. `, `? `, `! `, or the line's end
/// after one of them); each piece says whether it ends its sentence.
fn pieces(line: &str) -> Vec<(&str, bool)> {
    let mut out = Vec::new();
    let mut start = 0;
    let bytes = line.as_bytes();
    for (i, b) in bytes.iter().enumerate() {
        let next = bytes.get(i.saturating_add(1));
        if matches!(b, b'.' | b'?' | b'!') && next.is_none_or(u8::is_ascii_whitespace) {
            out.push((line.get(start..=i).unwrap_or_default().trim(), true));
            start = i.saturating_add(1);
        }
    }
    let rest = line.get(start..).unwrap_or_default().trim();
    if !rest.is_empty() {
        out.push((rest, false));
    }
    out
}

/// Every counted sentence, with its kind; licence headers are skipped whole.
fn counted(file: &SourceFile) -> Vec<(Kind, Sentence)> {
    let spans = &file.parsed().comments;
    let mut out = Vec::new();
    for (first, last) in blocks(spans) {
        let Some(block) = spans.get(first..=last) else { continue };
        let all = sentences(file, block);
        if all.iter().any(|(_, s)| hit(&LICENCE, s)) {
            continue;
        }
        let each: Vec<Vec<Kind>> = all.iter().map(|s| kinds(&s.1)).collect();
        for (i, (sentence, of)) in all.iter().zip(&each).enumerate() {
            // "Coarse on purpose. A finer age would …": the next sentence is the reason.
            let explained = each.get(i.saturating_add(1)).is_some_and(|next| !next.contains(&Kind::Defence));
            let counts = of.iter().filter(|k| !(**k == Kind::Defence && explained));
            out.extend(counts.map(|k| (*k, sentence.clone())));
        }
    }
    out
}

fn findings(file: &SourceFile, allow: u64) -> Vec<Finding> {
    let counted = counted(file);
    let mut out = Vec::new();
    for kind in KINDS {
        let of: Vec<&Sentence> = counted.iter().filter(|(k, _)| *k == kind).map(|(_, s)| s).collect();
        let n = u64::try_from(of.len()).unwrap_or(u64::MAX);
        let Some((row, first)) = of.first().filter(|_| n > allow) else { continue };
        let quote: String = first.chars().take(80).collect();
        let message = format!("{n} comments of kind {} (\"{quote}\") — {}", kind.id(), kind.advice());
        let line = line_of(*row);
        let mut f = Finding::new("comment-narration", kind.id(), Severity::Low, &file.rel, line, kind.id(), &message);
        f.measure = Some(n);
        out.push(f);
    }
    out
}

#[cfg(test)]
mod tests;
