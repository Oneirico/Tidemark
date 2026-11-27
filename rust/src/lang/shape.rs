//! An expression or a body as a sequence of tokens, so that two can be
//! compared by their structure and not by their spelling (`test-mirror`):
//! whitespace and comments go, a function's parameters and a call's
//! arguments become numbered slots, and literals may be masked. Read from the
//! tree with the field names every grammar here shares; nothing here knows
//! which language it reads.
use tree_sitter::{Node, Tree};

use super::functions::Function;
use super::{Span, text_of};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Token<'s> {
    /// A leaf as written: a name, an operator, a bracket.
    Text(&'s str),
    /// A parameter, or the argument passed for it: bit `i` for the `i`th. An
    /// argument passed twice (`add(2, 2)`) has both bits.
    Slot(u64),
    /// A literal, when literals are masked.
    Literal,
}

impl Token<'_> {
    /// A name, a literal or a slot: not punctuation or an operator, which
    /// languages spend at different rates on the same test.
    pub fn is_word(&self) -> bool {
        match self {
            Token::Text(t) => t.chars().any(char::is_alphanumeric),
            Token::Slot(_) | Token::Literal => true,
        }
    }
}

/// Whether two token sequences are the same shape: equal text, and slots that
/// share a parameter.
pub fn same(a: &[Token], b: &[Token]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|pair| match pair {
            (Token::Slot(x), Token::Slot(y)) => x & y != 0,
            (x, y) => x == y,
        })
}

/// What `node` holds, as tokens. `slot` names a node that stands for
/// parameters (non-zero); `mask` turns every literal a table row could hold
/// into `Literal` (see `is_row`).
pub fn tokens<'s>(
    node: Node,
    text: &'s str,
    comments: &[Span],
    slot: &dyn Fn(Node) -> u64,
    mask: bool,
) -> Vec<Token<'s>> {
    let mut out = Vec::new();
    let mut stack = vec![node];
    while let Some(at) = stack.pop() {
        if is_comment(&at, comments) {
            continue;
        }
        let bits = slot(at);
        if bits != 0 {
            out.push(Token::Slot(bits));
        } else if mask && is_literal(at.kind()) && is_row(text_of(&at, text)) {
            out.push(Token::Literal);
        } else if at.child_count() == 0 || (is_literal(at.kind()) && !interpolates(&at)) {
            // A string is its whole text: its children are its quotes and
            // escapes, not the words between them.
            let leaf = text_of(&at, text).trim();
            if !leaf.is_empty() {
                out.push(Token::Text(leaf));
            }
        } else {
            let mut cursor = at.walk();
            let children: Vec<Node> = at.children(&mut cursor).collect();
            stack.extend(children.into_iter().rev());
        }
    }
    out
}

/// A string, a number, a boolean, a character: what a table-driven test
/// varies from row to row.
pub fn is_literal(kind: &str) -> bool {
    ["string", "number", "integer", "float", "char_literal", "boolean"].iter().any(|k| kind.contains(k))
        || matches!(kind, "true" | "false" | "none" | "null" | "nil" | "nothing")
}

/// A string with code in it (`f"{x}"`, `` `${x}` ``), whose code is read.
fn interpolates(node: &Node) -> bool {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).any(|c| c.kind().contains("interpolation") || c.kind().contains("substitution"))
}

/// Longer than this, a literal is the test's subject, not a value of it.
const ROW_CHARS: usize = 40;

/// A value a table-driven test would take from a row: short, one line. A
/// fixture — a source text, a document, several lines — is what its test is
/// about: two tests that differ in one are two cases, each named for what it
/// shows, not one case copied.
fn is_row(literal: &str) -> bool {
    literal.chars().count() <= ROW_CHARS && !literal.contains('\n') && !literal.contains("\\n")
}

fn is_comment(node: &Node, comments: &[Span]) -> bool {
    comments
        .binary_search_by_key(&node.start_byte(), |c| c.start_byte)
        .is_ok_and(|i| comments.get(i).is_some_and(|c| c.end_byte == node.end_byte()))
}

/// Statements that only hold what they return: a block of one statement, a
/// `return`, an expression used as a statement.
const WRAPPERS: &[&str] =
    &["statement_block", "block", "expression_statement", "return_statement", "return_expression"];

/// The one expression a function body computes: `return e`, `{ e }`, an
/// expression body. None when the body does anything else first.
pub fn returned<'t>(tree: &'t Tree, body: Span, comments: &[Span]) -> Option<Node<'t>> {
    let covering = tree.root_node().descendant_for_byte_range(body.start_byte, body.end_byte)?;
    let mut nodes = if covering.start_byte() == body.start_byte && covering.end_byte() == body.end_byte {
        vec![covering]
    } else {
        // A body with no node of its own (Julia's `function … end`).
        let mut cursor = covering.walk();
        covering
            .named_children(&mut cursor)
            .filter(|c| body.start_byte <= c.start_byte() && c.end_byte() <= body.end_byte)
            .collect()
    };
    loop {
        nodes.retain(|n| !is_comment(n, comments) && !is_docstring(n));
        let [only] = nodes.as_slice() else { return None };
        let only = *only;
        if !WRAPPERS.contains(&only.kind()) {
            return Some(only);
        }
        let mut cursor = only.walk();
        nodes = only.named_children(&mut cursor).collect();
    }
}

/// The statements a body runs, in order: a block's, or the one expression
/// an arrow function's body is. Comments and docstrings are not run.
pub fn statements<'t>(body: Node<'t>, comments: &[Span]) -> Vec<Node<'t>> {
    if !matches!(body.kind(), "statement_block" | "block") {
        return vec![body];
    }
    let mut cursor = body.walk();
    body.named_children(&mut cursor).filter(|n| !is_comment(n, comments) && !is_docstring(n)).collect()
}

/// A string standing alone as a statement documents; it computes nothing.
fn is_docstring(node: &Node) -> bool {
    node.kind() == "expression_statement" && node.named_child(0).is_some_and(|c| c.kind() == "string")
}

/// Lists that declare parameters, in every grammar here.
const PARAMETER_LISTS: &[&str] = &["formal_parameters", "parameters", "closure_parameters", "argument_list"];

/// The names of a function's parameters, in order; `span` is the whole
/// definition, `body` what runs. A parameter that is a pattern
/// (`{ a, b }`) is named by its first name, which no argument matches.
pub fn parameters<'s>(tree: &Tree, span: Span, body: Span, text: &'s str) -> Vec<&'s str> {
    let Some(node) = tree.root_node().descendant_for_byte_range(span.start_byte, span.end_byte) else {
        return Vec::new();
    };
    // `x => …` declares its one parameter bare.
    if let Some(one) = node.child_by_field_name("parameter") {
        return vec![text_of(&one, text)];
    }
    let mut stack = vec![node];
    while let Some(at) = stack.pop() {
        if at.start_byte() >= body.start_byte {
            continue;
        }
        if PARAMETER_LISTS.contains(&at.kind()) {
            let mut cursor = at.walk();
            return at.named_children(&mut cursor).filter_map(|p| first_name(p, text)).collect();
        }
        let mut cursor = at.walk();
        let children: Vec<Node> = at.named_children(&mut cursor).collect();
        stack.extend(children.into_iter().rev());
    }
    Vec::new()
}

fn first_name<'s>(node: Node, text: &'s str) -> Option<&'s str> {
    let mut stack = vec![node];
    while let Some(at) = stack.pop() {
        if matches!(at.kind(), "identifier" | "self") {
            return Some(text_of(&at, text));
        }
        let mut cursor = at.walk();
        let children: Vec<Node> = at.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev());
    }
    None
}

/// A call's callee, its last name (`total` of `cart.total`), and its
/// positional arguments; None when `node` is not a call. An awaited call is
/// the call.
pub fn call_of<'t, 's>(node: Node<'t>, text: &'s str) -> Option<(&'s str, Vec<Node<'t>>)> {
    let node = if node.kind() == "await_expression" { node.named_child(0)? } else { node };
    if !matches!(node.kind(), "call" | "call_expression") {
        return None;
    }
    let callee = node.child_by_field_name("function").or_else(|| node.named_child(0))?;
    let args = node.child_by_field_name("arguments").or_else(|| node.named_child(1))?;
    let name = text_of(&callee, text).rsplit(['.', ':']).next()?.trim();
    let mut cursor = args.walk();
    let args: Vec<Node> = args
        .named_children(&mut cursor)
        .filter(|a| !a.kind().contains("comment") && a.kind() != "keyword_argument")
        .collect();
    Some((name, args))
}

/// What `function` returns, its parameters as slots, for a call that passes
/// `args` positional arguments; and the returned expression. A method's
/// receiver (`self`, `cls`) is not passed in the parentheses.
pub fn returned_shape<'t, 's>(
    tree: &'t Tree,
    function: &Function,
    text: &'s str,
    comments: &[Span],
    args: usize,
) -> Option<(Vec<Token<'s>>, Node<'t>)> {
    let mut names = parameters(tree, function.span, function.body, text);
    if names.len() == args.saturating_add(1) && names.first().is_some_and(|n| matches!(*n, "self" | "cls")) {
        names.remove(0);
    }
    if args > names.len() {
        return None;
    }
    let expr = returned(tree, function.body, comments)?;
    let slot = |n: Node| {
        if n.child_count() != 0 || n.kind() != "identifier" {
            return 0;
        }
        names.iter().position(|p| *p == text_of(&n, text)).map_or(0, bit)
    };
    Some((tokens(expr, text, comments, &slot, false), expr))
}

/// What `node` holds, each of a call's `args` as the slot of its position.
pub fn argued_shape<'s>(node: Node, args: &[Node], text: &'s str, comments: &[Span]) -> Vec<Token<'s>> {
    let squash = |n: &Node| text_of(n, text).split_whitespace().collect::<String>();
    let squashed: Vec<(&str, String)> = args.iter().map(|a| (a.kind(), squash(a))).collect();
    let slot = |n: Node| {
        let mut bits = 0;
        for (i, (kind, arg)) in squashed.iter().enumerate() {
            if *kind == n.kind() && *arg == squash(&n) {
                bits |= bit(i);
            }
        }
        bits
    };
    tokens(node, text, comments, &slot, false)
}

/// Bit `i`, or none past the 64th.
fn bit(i: usize) -> u64 {
    u32::try_from(i).ok().and_then(|i| 1u64.checked_shl(i)).unwrap_or(0)
}
