//! One walk of a file's tree that measures every function in it. A nested
//! function is measured on its own: what it holds is not its holder's.
use std::collections::HashSet;

use tree_sitter::{Node, Tree};

use crate::checks::context::SourceFile;
use crate::checks::size::{count_code, line_of};
use crate::lang::functions::Functions;
use crate::lang::health::Health;
use crate::lang::{Captures, captures};

/// What the walk counts in one function: each chunk's depth and each
/// condition's operators, which `Measures` (the health score's) sums up.
#[derive(Debug, Default)]
pub(super) struct Tally {
    pub name: String,
    /// The class, `impl` or receiver it is a method of; carried, never keyed by.
    pub owner: Option<String>,
    /// 1-based.
    pub line: u32,
    /// 1 + decision points.
    pub complexity: u64,
    /// The deepest control block.
    pub nesting: u64,
    /// Per outermost control block, how deep it nests.
    pub chunks: Vec<u64>,
    pub params: u64,
    /// Per `if`/`while` condition: its 1-based line and its boolean operators.
    pub conditions: Vec<(u32, u64)>,
    /// Code lines as `size` counts them, nested functions' included.
    pub lines: u64,
}

/// Where the walk is: the function it is in, and inside that function the
/// control depth, the outermost block and the condition it is in.
#[derive(Clone, Copy, Default)]
struct Frame {
    owner: Option<usize>,
    depth: u64,
    chunk: Option<usize>,
    condition: Option<usize>,
}

/// The nodes the pack's queries pick out, by id.
struct Marks {
    decisions: HashSet<usize>,
    booleans: HashSet<usize>,
    conditions: HashSet<usize>,
    blocks: HashSet<usize>,
    chained: HashSet<usize>,
}

fn ids(found: &[Captures], name: &str) -> HashSet<usize> {
    found.iter().flat_map(|c| c.all(name)).map(|n| n.id()).collect()
}

fn marks(file: &SourceFile, tree: &Tree, health: &Health) -> Marks {
    let q = |src| captures(file.pack, &file.rel, tree, &file.text, src);
    let blocks = q(health.blocks);
    Marks {
        decisions: ids(&q(health.decisions), "decision"),
        booleans: ids(&q(health.booleans), "operator"),
        conditions: ids(&q(health.conditions), "condition"),
        chained: ids(&blocks, "chained"),
        blocks: ids(&blocks, "block"),
    }
}

struct Walk<'a> {
    file: &'a SourceFile,
    functions: &'a Functions,
    health: &'a Health,
    marks: Marks,
    out: Vec<Tally>,
}

pub(super) fn measures(file: &SourceFile, functions: &Functions, health: &Health) -> Vec<Tally> {
    let Some(tree) = file.parsed().tree.as_ref() else { return Vec::new() };
    let marks = marks(file, tree, health);
    let mut walk = Walk { file, functions, health, marks, out: Vec::new() };
    let mut cursor = tree.walk();
    // One frame per node from the root to the cursor.
    let mut stack = vec![walk.enter(cursor.node(), Frame::default())];
    loop {
        if cursor.goto_first_child() {
            let parent = stack.last().copied().unwrap_or_default();
            stack.push(walk.enter(cursor.node(), parent));
            continue;
        }
        loop {
            stack.pop();
            if cursor.goto_next_sibling() {
                let parent = stack.last().copied().unwrap_or_default();
                stack.push(walk.enter(cursor.node(), parent));
                break;
            }
            if !cursor.goto_parent() {
                return walk.out;
            }
        }
    }
}

impl Walk<'_> {
    /// Count what `node` is, and return the frame its children are in.
    fn enter(&mut self, node: Node, parent: Frame) -> Frame {
        let text = &self.file.text;
        if let Some(f) = (self.functions.describe)(node, text) {
            let uncounted = (self.health.uncounted)(node, text);
            let params = u64::try_from(f.params.saturating_sub(uncounted)).unwrap_or(u64::MAX);
            let line = line_of(f.span.start_line);
            let code = self.file.code().get(f.span.start_line..=f.span.end_line).unwrap_or_default();
            let lines = count_code(code.iter());
            self.out.push(Tally {
                name: f.name,
                owner: f.owner,
                line,
                complexity: 1,
                params,
                lines,
                ..Tally::default()
            });
            return Frame { owner: Some(self.out.len().saturating_sub(1)), ..Frame::default() };
        }
        let mut frame = parent;
        let Some(m) = frame.owner.and_then(|i| self.out.get_mut(i)) else { return frame };
        let id = node.id();
        if self.marks.decisions.contains(&id) {
            m.complexity = m.complexity.saturating_add(1);
        }
        if self.marks.blocks.contains(&id) && !self.marks.chained.contains(&id) {
            frame.depth = frame.depth.saturating_add(1);
            m.nesting = m.nesting.max(frame.depth);
            if frame.depth == 1 {
                m.chunks.push(1);
                frame.chunk = Some(m.chunks.len().saturating_sub(1));
            } else if let Some(chunk) = frame.chunk.and_then(|c| m.chunks.get_mut(c)) {
                *chunk = (*chunk).max(frame.depth);
            }
        }
        if self.marks.conditions.contains(&id) {
            // At the line of its `if` or `while`, which is where a reader sees it.
            let at = node.parent().unwrap_or(node).start_position().row;
            m.conditions.push((line_of(at), 0));
            frame.condition = Some(m.conditions.len().saturating_sub(1));
        }
        if self.marks.booleans.contains(&id)
            && let Some((_, n)) = frame.condition.and_then(|c| m.conditions.get_mut(c))
        {
            *n = n.saturating_add(1);
        }
        frame
    }
}
