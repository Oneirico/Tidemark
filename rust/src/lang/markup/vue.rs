//! A Vue component's blocks: the `<script>` and `<style>` at its top level.
//! What its `<template>`, or a block of a plugin's (`<docs>`), holds is not one.
use super::{Block, Special, closing, named, next_tag, special, tag_end};

const TEMPLATE: &str = "template";

pub(super) fn blocks(text: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut at = Some(0);
    while let Some(open) = at.and_then(|at| next_tag(text, at)) {
        at = match special(text, open) {
            Special::None => other(text, open),
            Special::Skip(next) => next,
            // On past the `</`, which opens nothing.
            Special::Block(block, next) => {
                out.push(block);
                next.map(|n| if text.get(n..).is_some_and(|r| r.starts_with("</")) { n + 2 } else { n })
            }
        };
    }
    out
}

/// Past the block of another name at `open`, with what it holds.
fn other(text: &str, open: usize) -> Option<usize> {
    let rest = text.get(open + 1..)?;
    if !rest.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return Some(open + 1);
    }
    let end = tag_end(rest)?;
    let tag = rest.get(..end)?;
    let start = open + 1 + end;
    if tag.ends_with("/>") {
        return Some(start);
    }
    let name = tag.split(|c: char| c.is_whitespace() || c == '>').next()?;
    let close = if name == TEMPLATE { template_end(text, start) } else { closing(text, start, name) };
    close.map(|c| c + 2)
}

/// Where the `</template` is that closes the one whose contents start at
/// `from`: templates nest. The last there is, where they do not balance.
fn template_end(text: &str, from: usize) -> Option<usize> {
    let (mut at, mut open, mut last) = (from, 1usize, None);
    while let Some(tag) = next_tag(text, at) {
        let rest = text.get(tag..)?;
        at = tag + 1;
        if let Some(inside) = rest.strip_prefix("<!--") {
            let Some(end) = inside.find("-->") else { break };
            at = tag + 4 + end + 3;
        } else if named(rest, 1, TEMPLATE) {
            let Some(end) = tag_end(rest) else { break };
            open += usize::from(!rest.get(..end)?.ends_with("/>"));
            at = tag + end;
        } else if rest.starts_with("</") && named(rest, 2, TEMPLATE) {
            last = Some(tag);
            open -= 1;
            if open == 0 {
                break;
            }
        }
    }
    last
}
