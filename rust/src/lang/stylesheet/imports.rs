//! The stylesheets a text brings in: `@import`, `@use` and Tailwind's
//! `@plugin` in a sheet, `import "x.css"` in code, `<link href="x.css">` in a
//! page. What each one names is for the caller to look for.
use std::sync::LazyLock;

use regex::Regex;

static IMPORTS: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let at = r#"@(?:import|use|forward|plugin)\s+(?:url\(\s*["']?|["'])([^"'\s;)]+)"#;
    let code = r#"\b(?:import|from|require)\b[\s(]*["'`]([^"'`\n]+\.(?:css|scss|sass|less))(?:\?[^"'`\n]*)?["'`]"#;
    let link = r#"<link\b[^>]*?\bhref\s*=\s*\{?\s*["'`]([^"'`]+\.css)\b"#;
    Regex::new(&format!("(?i){at}|{code}|{link}")).ok()
});

/// Each as written: `./a.css`, `pkg/dist/a.css`, `https://host/a.css`, `sass:math`.
pub fn imported(text: &str) -> Vec<&str> {
    let Some(imports) = IMPORTS.as_ref() else { return Vec::new() };
    let found = imports.captures_iter(text);
    found.filter_map(|c| c.iter().skip(1).flatten().next()).map(|m| m.as_str()).collect()
}
