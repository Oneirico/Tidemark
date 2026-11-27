//! The `health` capability (see caps.rs): how tangled a function is, for
//! `complexity`, and what scaffolding looks like, for `stubs`. The queries are
//! data (ADR-0003 §2.2); each names what it captures below.
use tree_sitter::Node;

/// What a pack provides for this capability.
pub struct Health {
    /// Every `@decision` is one decision point: a branch, a loop, a `case`, a
    /// handler, a short-circuit operator, a ternary.
    pub decisions: &'static str,
    /// Every `@operator` is one boolean operator (`&&`, `||`, `and`, `or`).
    pub booleans: &'static str,
    /// Every `@condition` is the condition of an `if`, `elif` or `while`.
    pub conditions: &'static str,
    /// Every `@block` is a control block that nests what it holds; a `@chained`
    /// one continues the block around it (`else if`) and adds no level.
    pub blocks: &'static str,
    /// How many of the parameters a function `node` declares are not passed by
    /// its caller: a receiver (`self`, `cls`), a separator (`*`, `/`) — or
    /// not its author's to choose: all of them, for a method another
    /// module's function sets the arity of (Julia's `function Base.show(…)`).
    pub uncounted: fn(Node, &str) -> usize,
    pub stubs: Stubs,
}

/// Scaffolding left in code, for `stubs`.
pub struct Stubs {
    /// Every `@stub` is a statement that says "not implemented".
    pub not_implemented: &'static str,
    /// Whether a function `node` is abstract: a contract, whose not-implemented
    /// body is the point, not a stub.
    pub is_abstract: fn(Node, &str) -> bool,
    /// For a function `node` whose body does nothing, the statement that is all
    /// it does (`pass`, `return None`).
    pub empty_body: fn(Node, &str) -> Option<String>,
}

/// For a pack with nothing to say about a function: none uncounted, none
/// abstract, none empty.
pub fn none(_: Node, _: &str) -> usize {
    0
}

pub fn never(_: Node, _: &str) -> bool {
    false
}

pub fn nothing(_: Node, _: &str) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use crate::lang::{compile, packs};

    #[test]
    fn every_health_query_compiles_on_every_grammar_of_its_pack() {
        for pack in packs() {
            let Some(h) = pack.caps.health else { continue };
            for ext in pack.extensions {
                let path = format!("a{ext}");
                for q in [h.decisions, h.booleans, h.conditions, h.blocks, h.stubs.not_implemented] {
                    compile(pack, &path, q).unwrap();
                }
            }
        }
    }
}
