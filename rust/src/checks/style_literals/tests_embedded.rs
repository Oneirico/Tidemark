//! CSS in a string of code (#151): each rule with what it must count beside
//! what it must not.
use serde_json::json;

use super::StyleLiterals;
use super::tests_tokens::{TOKENS, messages, undefined};
use crate::checks::finding::Finding;
use crate::checks::test_count::harness::findings;

/// `line kind declaration` in one file, in order found.
fn at(rel: &str, text: &str) -> Vec<String> {
    let all = findings(&StyleLiterals, json!({}), &[(rel, text)]);
    let shown = |f: &Finding| {
        assert_eq!(f.key, f.rule, "keyed by kind alone");
        format!("{} {} {}", f.line, f.rule, f.message.split('`').nth(1).unwrap_or_default())
    };
    all.iter().map(shown).collect()
}

fn tsx(text: &str) -> Vec<String> {
    at("src/a.tsx", text)
}

const NONE: [&str; 0] = [];

#[test]
fn every_way_to_tag_a_librarys_template_is_read() {
    for (import, tag) in [
        ("import { css } from \"styled-components\";", "css"),
        ("import styled from \"@emotion/styled\";", "styled.div"),
        ("import styled from 'styled-components';", "styled(Button)"),
        ("import { styled } from \"@linaria/react\";", "styled.div<{ wide: boolean }>"),
        ("import styled from \"styled-components\";", "styled(Link).attrs({ rel: \"x\" })"),
        ("import styled from \"styled-components\";", "styled.a.withConfig({ displayName: \"x\" })<P>"),
        ("import { css as rules } from \"@emotion/react\";", "rules"),
        ("import * as emotion from \"@emotion/css\";", "emotion.css"),
        ("import css from \"styled-jsx/css\";", "css.global"),
        ("import { css, html } from 'lit';", "css"),
        ("const { css: c } = require(\"styled-components\");", "c"),
        ("const styled = require(\"styled-components\").default;", "styled.p"),
    ] {
        let text = format!("{import}\nexport const A = {tag}`\n  padding: 12px;\n  color: #333;\n`;\n");
        assert_eq!(tsx(&text), ["3 size padding: 12px", "4 colour color: #333"], "{import} {tag}");
    }
}

#[test]
fn rules_keyframes_and_a_bare_declaration_are_read() {
    let text = "import styled, { createGlobalStyle, css, keyframes } from \"styled-components\";
const G = createGlobalStyle`
  body { margin: 8px }
  @media (max-width: 600px) { a { z-index: 5 } }
`;
const K = keyframes`from { top: 4px } to { top: 0 }`;
const one = css`color: #abc`;
const N = styled.div`
  // width: 1px; it's a comment to the library
  gap: 2px; // so is this
  &:hover, .b:not(.c) { height: 3px }
  @font-face { font-size: 9px }
  /* left: 1px */
  right: 5px;
`;
";
    let want = [
        "3 size margin: 8px",
        "4 z-index z-index: 5",
        "6 size top: 4px",
        "7 colour color: #abc",
        "10 size gap: 2px",
        "11 size height: 3px",
        "14 size right: 5px",
    ];
    assert_eq!(tsx(text), want);
}

#[test]
fn an_interpolated_value_is_not_typed_by_hand_and_the_rest_is_read() {
    let text = "import styled, { css } from \"styled-components\";
const A = styled.div`
  ${mixin}
  gap: 1px;
  ${(p) => ({
    width: 3,
  })};
  ${prop}: 8px;
  margin-${side}: 8px;
  ${mixin} top: 2px;
  padding: ${space}px 8px;
  border: 1px solid ${(p) => p.theme.line};
  width: calc(100% - ${side}px - 4px);
  background: url(\"${image}\") #fff;
  ${Button}:hover & , .x-${name} { left: 3px }
  @media ${phone} { right: 4px }
  color: ${(p) => (p.on ? \"#fff\" : \"#000\")};
  bottom: 5px
`;
";
    let want =
        ["4 size gap: 1px", "10 size top: 2px", "15 size left: 3px", "16 size right: 4px", "18 size bottom: 5px"];
    assert_eq!(tsx(text), want);
}

#[test]
fn a_template_inside_a_librarys_is_its_css_whatever_its_tag() {
    let text = "import styled, { css } from \"styled-components\";
import { tablet } from \"./media\";
const A = styled.div`
  ${tablet(\"min\")`
    padding: 24px;
  `}
  ${(p) => p.on && css`top: 1px;`}
  ${(p) => p.on && `left: 2px;`}
  width: ${(p) => `${p.width}px`};
`;
const after = tablet`padding: 9px;`;
";
    assert_eq!(tsx(text), ["5 size padding: 24px", "7 size top: 1px", "8 size left: 2px"]);
}

#[test]
fn a_tag_that_is_no_style_librarys_is_not_read() {
    for text in [
        "const css = String.raw;\nconst a = css`padding: 8px;`;\n",
        "import { css } from \"./highlight\";\nconst a = css`padding: 8px;`;\n",
        "import { css } from \"@codemirror/lang-css\";\nconst a = css`padding: 8px;`;\n",
        "import { styled } from \"litter\";\nconst a = styled.p`padding: 8px;`;\n",
        // Lit's own, but it takes HTML.
        "import { html } from \"lit\";\nconst a = html`<p>padding: 8px;</p>`;\n",
        // It only looks like CSS.
        "import { css } from \"lit\";\nconst a = `.a { padding: 8px; }`;\n",
        "// see `style.css`\nconst a = `the padding: 8px;`;\n",
    ] {
        assert_eq!(tsx(text), NONE, "{text}");
    }
    let library = "import { css } from \"lit\";\nconst a = css`.a { padding: 8px; }`;\n";
    assert_eq!(tsx(library), ["2 size padding: 8px"]);
    // Tests are not scanned, as ever.
    assert_eq!(at("src/a.test.ts", library), NONE);
}

#[test]
fn a_style_element_in_a_string_or_in_jsx_is_read() {
    let page = "export const page = (t: string) => `<!doctype html>
<title>${t}</title>
<style nonce=\"${nonce}\">
  p { gap: 1px; color: ${ink}; top: 2px }
  left: 3px;
</style>
<style>${SHEET}</style>
<p style=\"margin: 8px\">padding: 8px;</p>
<!--[if IE]><style>p { gap: 5px }</style><![endif]-->
<STYLE>b { right: 4px }</STYLE>`;
";
    assert_eq!(at("src/page.ts", page), ["4 size gap: 1px", "4 size top: 2px", "10 size right: 4px"]);
    let jsx = "const A = () => (
  <>
    <style jsx>{`
      p { gap: 1px }
    `}</style>
    <style>{SHEET}</style>
    <Style>{`p { gap: 2px }`}</Style>
    <code>{`p { gap: 3px }`}</code>
  </>
);
";
    assert_eq!(tsx(jsx), ["4 size gap: 1px"]);
}

#[test]
fn a_mention_of_the_element_and_an_e_mail_are_not_read() {
    for text in [
        // Never closed, so a sentence and no element.
        "const a = `Put it in a <style> block: p { gap: 1px }`;\n",
        "const strip = (h) => h.replace(/<style>p{gap:1px}<\\/style>/g, ``);\n",
        "const fixture = \"<style>p { gap: 1px }</style>\";\n",
        "const mail = `<style>p { gap: 1px } .ExternalClass { width: 100% }</style>`;\n",
        "const mail = `<!--[if mso]><i></i><![endif]--><style>p { gap: 1px }</style>`;\n",
        "const mail = `<style>p { gap: 1px; mso-line-height-rule: exactly }</style>`;\n",
        "const mail = `<style>#outlook a { padding: 0 } p { gap: 1px }</style>`;\n",
        "const mail = `<meta name=\"x-apple-disable-message-reformatting\"><style>p { gap: 1px }</style>`;\n",
    ] {
        assert_eq!(at("src/a.js", text), NONE, "{text}");
    }
    // A page that is printed has `var()`.
    let printed = "const a = `<style>@page { margin: 9px } @media print { p { gap: 1px } }</style>`;\n";
    assert_eq!(at("src/a.js", printed), ["1 size gap: 1px"]);
}

#[test]
fn a_token_read_in_a_template_is_looked_for_and_one_defined_there_is_found() {
    let reads = "import { css } from \"lit\";
const a = css`
  color: var(--t-ikn);
  padding: ${x} var(--t-new);
  top: var(--t-${name}); left: var(--t-gap);
`;
const b = `<style>p { gap: var(--t-gpa) }</style>`;
";
    // `--t-${name}` is read, not defined: it names no other token.
    let supplied = json!({"supplied": []});
    let want = ["src/a.ts:3 --t-ikn", "src/a.ts:4 --t-new", "src/a.ts:7 --t-gpa"];
    assert_eq!(undefined(supplied.clone(), &[("src/a.ts", reads), TOKENS]), want);
    let defines = "import { css } from \"lit\";
const d = css`:host { --t-new: ${x}; }`;
const p = `<style>:root { --t-gpa: 1px }</style>`;
";
    let files = [("src/a.ts", reads), ("src/b.ts", defines), TOKENS];
    assert_eq!(undefined(supplied, &files), ["src/a.ts:3 --t-ikn"]);
}

#[test]
fn a_value_in_a_template_is_told_the_token_in_its_reach() {
    let text = "import { css } from \"styled-components\";
const a = css`color: #1a2b3c;`;
const b = `<style>p { color: #1a2b3c }</style>`;
";
    let want = [
        "`color: #1a2b3c`: this is `--t-ink`; take it from the token",
        // A page of its own, without the package's sheets.
        "`color: #1a2b3c`: a colour typed by hand; take it from the theme's colour tokens",
    ];
    assert_eq!(messages(&[("src/a.ts", text), TOKENS]), want);
}

/// A component's script is code (#150), so CSS in its strings is read, once,
/// on the file's lines, beside what its `<style>` block holds.
#[test]
fn a_template_in_a_components_script_is_read() {
    let astro = "---\nimport { css } from \"@emotion/css\";\nconst a = css`padding: 12px;`;\n---\n<p class={a}>x</p>\n<style>p { margin: 4px }</style>\n";
    assert_eq!(at("src/a.astro", astro), ["3 size padding: 12px"]);
    let mut both = messages(&[("src/a.astro", astro)]);
    both.sort();
    assert_eq!(both.len(), 2, "{both:?}");
    assert!(both.iter().zip(["`margin: 4px`", "`padding: 12px`"]).all(|(m, start)| m.starts_with(start)), "{both:?}");
    let markup = "<p>{\"css`padding: 12px`\"}</p>\n";
    assert_eq!(at("src/a.svelte", markup), NONE);
}

#[test]
fn a_token_a_components_script_defines_is_known_by_its_value() {
    let script = "import { createGlobalStyle } from \"styled-components\";\nconst G = createGlobalStyle`:root { --c-ink: #1a2b3c } a { color: var(--c-ink) }`;";
    let vue = format!("<template><p/></template>\n<script>\n{script}\n</script>\n");
    let css = "b { color: #1a2b3c }";
    assert_eq!(
        messages(&[("src/a.vue", &vue), ("src/b.css", css)]),
        ["`color: #1a2b3c`: this is `--c-ink`; take it from the token"]
    );
}
