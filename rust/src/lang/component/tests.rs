use super::*;
use crate::lang::{JAVASCRIPT, parse};

/// The scripts of `text`, each line trimmed, the empty ones left out.
fn read(path: &str, text: &str) -> Vec<String> {
    let got = scripts(path, text).unwrap();
    assert_eq!((got.text.len(), got.joined.len()), (text.len(), text.len()), "{path}");
    let lines = |t: &str| t.split('\n').map(str::len).collect::<Vec<_>>();
    assert_eq!(lines(&got.text), lines(text), "each line is as long as the file's");
    got.text.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect()
}

fn issues(path: &str, text: &str) -> Vec<u32> {
    parse(&JAVASCRIPT, path, text, std::time::Duration::from_secs(5)).issues.iter().map(|i| i.line).collect()
}

#[test]
fn only_the_scripts_are_left_where_they_were() {
    let astro = "---\nimport A from './A.astro';\nconst é = 1;\n---\n<p>ünused {é}</p>\n<script>go()</script>\n<style>a{}</style>\n";
    assert_eq!(read("p.astro", astro), ["import A from './A.astro';", "const é = 1;", "go()"]);
    let text = scripts("p.astro", astro).unwrap().text;
    assert_eq!(text.find("go()"), astro.find("go()"));
    let svelte = "<script context=\"module\">a()</script>\n<script module>b()</script>\n<script lang=\"ts\">c()</script>\n<p on:click={d}/>";
    assert_eq!(read("P.svelte", svelte), ["a()", "b()", "c()"]);
    let vue =
        "<template><script>x()</script></template>\n<script>\r\na()</script>\n<script setup lang='ts'>b()</script>";
    assert_eq!(read("P.vue", vue), ["a()", "b()"]);
    assert!(read("p.astro", "<p>no script</p>").is_empty());
}

#[test]
fn another_file_is_no_component() {
    for path in ["a.ts", "a.html", "astro", "a.vue.ts", "a.astro/b.js", "a.md"] {
        assert!(scripts(path, "<script>a()</script>").is_none() && !is_component(path), "{path}");
    }
}

#[test]
fn a_script_that_is_not_javascript_is_left_out() {
    for tag in [
        "type=\"application/ld+json\"",
        "type='application/json' set:html={x}",
        "type=importmap",
        "type=\"speculationrules\"",
        "type=\"text/template\"",
        "lang=\"coffee\"",
        "src=\"https://x.test/a.js\"",
        "is:inline src=\"./a.js\"",
        "src={url}",
    ] {
        assert!(read("a.astro", &format!("<script {tag}>{{\"a\": 1}}</script>")).is_empty(), "{tag}");
    }
    for tag in [
        "",
        " type=\"module\"",
        " type=text/javascript",
        " async defer data-type=\"application/json\"",
        " lang = \"ts\"",
    ] {
        assert_eq!(read("a.astro", &format!("<script{tag}>a()</script>")), ["a()"], "{tag}");
    }
}

#[test]
fn a_bundled_src_is_an_import() {
    let vue = "<script lang=\"ts\" src=\"./x.ts\"></script>\n<script src='../y.js'/>";
    assert_eq!(read("a.vue", vue).len(), 2);
    assert_eq!(
        scripts("a.vue", vue).unwrap().text.split_whitespace().collect::<Vec<_>>().join(" "),
        "import \"./x.ts\" import '../y.js'"
    );
    assert!(issues("a.vue", vue).is_empty());
    // Svelte leaves the attribute to the browser, and an unquoted value is no string.
    assert!(read("a.svelte", vue).is_empty());
    assert!(read("a.astro", "<script src=./x.ts></script>").is_empty());
}

#[test]
fn each_dialect_is_read_as_what_it_is() {
    let dialect = |path: &str, tags: &[&str]| {
        let text: String = tags.iter().map(|t| format!("<script {t}></script>\n")).collect();
        scripts(path, &text).unwrap().dialect
    };
    assert_eq!(dialect("a.astro", &[""]), ".ts");
    assert_eq!(dialect("a.vue", &[""]), ".js");
    assert_eq!(dialect("a.vue", &["", "lang=ts"]), ".ts");
    assert_eq!(dialect("a.vue", &["lang='tsx'", "lang='ts'"]), ".tsx");
    assert_eq!(dialect("a.vue", &["lang='jsx'"]), ".js");
    // JSX, a comparison TypeScript reads as type arguments, and a cast TSX reads as an element.
    assert!(issues("a.vue", "<script lang=\"tsx\">const v = (x: number) => <b>{x}</b>;</script>").is_empty());
    assert!(issues("a.vue", "<script>const v = <b>{x}</b>;</script>").is_empty());
    assert!(issues("a.astro", "---\nconst v = <T>x;\n---").is_empty());
}

#[test]
fn what_a_framework_lets_a_script_say_parses() {
    let astro = "---\nconst { id } = Astro.params;\nif (!id) return Astro.redirect('/');\nconst x = await fetch(id);\nexport async function getStaticPaths() { return []; }\n---\n";
    assert!(issues("a.astro", astro).is_empty());
    assert!(issues("a.svelte", "<script>export let a = 1; $: b = a * 2; let c = $state(0);</script>").is_empty());
    let vue = "<script setup lang=\"ts\" generic=\"T extends { a: 1 }\">const p = defineProps<{ a: T }>()</script>";
    assert!(issues("a.vue", vue).is_empty());
}

#[test]
fn one_scripts_last_statement_does_not_run_on_into_the_next() {
    let text = "---\nconst a = b\n---\n<script>(function () {})()</script>\n<script>`x`</script>";
    let parsed = parse(&JAVASCRIPT, "a.astro", text, std::time::Duration::from_secs(5));
    let root = parsed.tree.as_ref().unwrap().root_node();
    let kinds: Vec<&str> =
        (0..root.named_child_count()).filter_map(|i| root.named_child(i as u32)).map(|n| n.kind()).collect();
    let statements: Vec<&&str> = kinds.iter().filter(|k| **k != "empty_statement").collect();
    assert_eq!(statements, [&"lexical_declaration", &"expression_statement", &"expression_statement"]);
}

#[test]
fn a_script_that_does_not_parse_says_so_at_its_line() {
    assert_eq!(issues("a.vue", "<template/>\n\n<script>\nconst = 1;\n</script>").first(), Some(&4));
    assert!(issues("a.vue", "<template>const = 1;</template>").is_empty());
    for torn in [
        "<script",
        "<script>",
        "---",
        "---\n",
        "<script src=\"./",
        "<script src=\"./a\"",
        "<script type=",
        "\u{feff}---\n`",
    ] {
        for path in ["a.astro", "a.svelte", "a.vue"] {
            issues(path, torn);
        }
    }
}
