//! Paths a Mermaid diagram names (#154): a node's label, or a `click`'s
//! target, written as a path (`src/engine/run.rs`). Architecture diagrams go
//! stale first; a label that is free text (`Payment service`) is not a claim.
use super::claims::{Claim, What, path};
use crate::lang::markdown::{Block, Kind};

pub fn is_mermaid(block: &Block) -> bool {
    matches!(&block.kind, Kind::Code { info: Some(info), .. } if info.split_whitespace().next() == Some("mermaid"))
}

/// One claim per label or `click` target that reads as a path.
pub fn claims(block: &Block, dir: &str) -> Vec<Claim> {
    let mut out = Vec::new();
    for (i, line) in block.text.lines().enumerate() {
        let line_no = block.lines.start.saturating_add(1).saturating_add(u32::try_from(i).unwrap_or(u32::MAX));
        for text in labels(line) {
            if let Some((candidates, name)) = path(text.trim(), dir) {
                out.push(Claim { what: What::Path { candidates }, name, line: line_no, at: 0 });
            }
        }
    }
    out
}

/// The texts inside a node's brackets or quotes: `A[x]`, `B(x)`, `C{x}`,
/// `D["x"]`, and `click A "x"`.
fn labels(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(open) = rest.find(['[', '(', '{', '"']) {
        let opener = rest.get(open..).and_then(|r| r.chars().next()).unwrap_or('[');
        let close = match opener {
            '[' => ']',
            '(' => ')',
            '{' => '}',
            _ => '"',
        };
        let after = rest.get(open + 1..).unwrap_or_default();
        let Some(end) = after.find(close) else { break };
        out.push(after.get(..end).unwrap_or_default().trim_matches(['"', '(', ')', '[', ']', '/', '\\']));
        rest = after.get(end + 1..).unwrap_or_default();
    }
    out
}
