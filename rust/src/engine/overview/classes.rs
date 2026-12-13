//! The classes of a round (#71): counted by kind, and the ones with the most
//! methods. `classes_of` is the one place that reads them from the run.
use std::cmp::Reverse;

use serde::Serialize;

use crate::checks::context::SourceFile;
use crate::engine::inventory::inventory;

/// A class as the inventory lists it (#71), with its file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassRow {
    pub file: String,
    pub name: String,
    /// `record`, `exception`, `interface`, `enum` or `class`.
    pub kind: String,
    pub methods: u64,
    pub code_lines: u64,
    pub line: u32,
}

/// Every class the run's files hold, as the inventory lists them (#71), in
/// its order: by path, then source order.
pub fn classes_of(sources: &[SourceFile]) -> Vec<ClassRow> {
    inventory(sources)
        .into_iter()
        .flat_map(|e| {
            e.classes.into_iter().map(move |c| ClassRow {
                file: e.path.to_owned(),
                name: c.name,
                kind: c.kind.to_owned(),
                methods: c.methods,
                code_lines: c.code_lines,
                line: c.line,
            })
        })
        .collect()
}

/// Every kind, always present, so a kind that appears in a later round has a
/// zero to compare with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ClassCounts {
    pub record: usize,
    pub exception: usize,
    pub interface: usize,
    #[serde(rename = "enum")]
    pub enumeration: usize,
    pub class: usize,
}

pub(super) fn counts(classes: &[ClassRow]) -> ClassCounts {
    let mut out = ClassCounts::default();
    for c in classes {
        let slot = match c.kind.as_str() {
            "record" => &mut out.record,
            "exception" => &mut out.exception,
            "interface" => &mut out.interface,
            "enum" => &mut out.enumeration,
            // A kind the format does not know yet is a class, not lost.
            _ => &mut out.class,
        };
        *slot += 1;
    }
    out
}

/// The `top` classes with the most methods, then the most lines.
pub(super) fn largest(classes: &[ClassRow], top: usize) -> Vec<ClassRow> {
    let mut sorted = classes.to_vec();
    sorted.sort_by(|a, b| {
        (Reverse(a.methods), Reverse(a.code_lines), &a.file, &a.name).cmp(&(
            Reverse(b.methods),
            Reverse(b.code_lines),
            &b.file,
            &b.name,
        ))
    });
    sorted.truncate(top);
    sorted
}
