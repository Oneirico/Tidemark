//! A route's path as its parts: what is fixed, what is a parameter, and the
//! words a fixed part is made of.

#[derive(Debug, PartialEq, Eq)]
pub enum Segment<'p> {
    /// Written out: `items`, `test-review`.
    Fixed(&'p str),
    /// A parameter, by its name: `:id`, `{id}`.
    Param(&'p str),
    /// A wildcard or a pattern: nothing is said of it.
    Other,
}

/// The parts of `path` between its slashes, empty ones left out.
pub fn segments(path: &str) -> Vec<Segment<'_>> {
    path.split('/').filter(|s| !s.is_empty()).map(segment).collect()
}

fn segment(part: &str) -> Segment<'_> {
    let name = |s: &str| s.len() - s.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '_').len();
    if let Some(rest) = part.strip_prefix(':') {
        return Segment::Param(rest.get(..name(rest)).unwrap_or_default());
    }
    if let Some(inner) = part.strip_prefix('{').and_then(|p| p.strip_suffix('}')) {
        return Segment::Param(inner.get(..name(inner)).unwrap_or_default());
    }
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~');
    if part.chars().all(plain) { Segment::Fixed(part) } else { Segment::Other }
}

/// The words of a fixed part, in lower case: `test-review`, `testReview` and
/// `test_review` are all `test`, `review`.
pub fn words(part: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut before: Option<char> = None;
    for c in part.chars() {
        let hump = c.is_ascii_uppercase() && before.is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
        if !c.is_ascii_alphanumeric() || hump || out.is_empty() {
            out.push(String::new());
        }
        if let Some(word) = out.last_mut().filter(|_| c.is_ascii_alphanumeric()) {
            word.push(c.to_ascii_lowercase());
        }
        before = Some(c);
    }
    out.retain(|w| !w.is_empty());
    out
}

/// How a fixed part of several words joins them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Case {
    Kebab,
    Camel,
    Snake,
}

impl Case {
    pub const ALL: [Case; 3] = [Case::Kebab, Case::Camel, Case::Snake];

    pub fn name(self) -> &'static str {
        match self {
            Case::Kebab => "kebab-case",
            Case::Camel => "camelCase",
            Case::Snake => "snake_case",
        }
    }
}

/// The case of a fixed part; none for one word, or a file's name (`openapi.json`).
pub fn case_of(part: &str) -> Option<Case> {
    if part.contains('.') || words(part).len() < 2 {
        return None;
    }
    Some(if part.contains('-') {
        Case::Kebab
    } else if part.contains('_') {
        Case::Snake
    } else {
        Case::Camel
    })
}
