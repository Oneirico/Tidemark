use std::collections::BTreeSet;
use std::time::Duration;

use regex::Regex;
use tree_sitter::Tree;

use crate::lang::text::{Fault, Site, Text, each_node, literals};
use crate::lang::{GO, captures, compile, parse, text_of};

fn tree(text: &str) -> Tree {
    let parsed = parse(&GO, "a.go", text, Duration::from_secs(5));
    assert!(parsed.issues.is_empty(), "{:?}\n{text}", parsed.issues);
    parsed.tree.unwrap()
}

fn cap() -> &'static Text {
    GO.caps.text.unwrap()
}

/// `kind@line` for every hatch, one per line and kind, as the check counts them.
fn hatches(text: &str) -> Vec<String> {
    let tree = tree(text);
    let mut hits = BTreeSet::new();
    for h in cap().hatches {
        match h.site {
            Site::Query(q) => {
                for m in captures(&GO, "a.go", &tree, text, q) {
                    hits.insert((m.get("hatch").unwrap().start_position().row + 1, h.kind));
                }
            }
            Site::Node(is) => each_node(&tree, |n| {
                if is(&n, text) {
                    hits.insert((n.start_position().row + 1, h.kind));
                }
            }),
            Site::Directive(_) => panic!("{}: Go's directives are patterns", h.kind),
            Site::Comment(re) => {
                let re = Regex::new(re).unwrap();
                for m in captures(&GO, "a.go", &tree, text, cap().comments) {
                    let c = m.get("comment").unwrap();
                    if re.is_match(text_of(&c, text)) {
                        hits.insert((c.start_position().row + 1, h.kind));
                    }
                }
            }
        }
    }
    hits.into_iter().map(|(line, kind)| format!("{kind}@{line}")).collect()
}

fn handlers(text: &str) -> Vec<(usize, Fault, String)> {
    let tree = tree(text);
    let mut out = Vec::new();
    each_node(&tree, |n| out.extend((cap().handler.unwrap())(&n, text).map(|h| (h.row + 1, h.fault, h.key))));
    out
}

#[test]
fn every_text_query_compiles() {
    for h in cap().hatches {
        if let Site::Query(q) = h.site {
            assert_eq!(compile(&GO, "a.go", q), Ok(()), "{}", h.kind);
        }
    }
}

#[test]
fn linter_directives_unsafe_and_an_unguarded_skip_are_hatches() {
    let text = "package a\n\nimport \"unsafe\"\n\nfunc f() {\n\tx := 1 //nolint\n\ty := 2 //nolint:errcheck // why\n\t//lint:ignore SA1019 old API\n\tz := 3 // #nosec G104\n}\n\n//lint:file-ignore U1000 generated\n//go:linkname now runtime.nanotime\nfunc now() int64\n\nfunc TestA(t *testing.T) {\n\tt.Skip(\"flaky\")\n}\n";
    assert_eq!(
        hatches(text),
        [
            "unsafe@3",
            "nolint-bare@6",
            "nolint@7",
            "lint-ignore@8",
            "nosec@9",
            "lint-ignore-file@12",
            "linkname@13",
            "test-skip@17"
        ]
    );
}

#[test]
fn the_words_in_prose_a_string_or_a_guarded_skip_are_not_hatches() {
    let text = "package a\n\nimport \"unsafeish\"\n\n// The nolint directive is described in the README.\nvar s = \"//nolint\"\n\n// #nosecurity is not gosec's.\nfunc TestA(t *testing.T) {\n\tif testing.Short() {\n\t\tt.Skip(\"slow\")\n\t}\n\tswitch os.Getenv(\"CI\") {\n\tcase \"\":\n\t\tt.SkipNow()\n\t}\n\tt.Run(\"x\", nil)\n}\n";
    assert_eq!(hatches(text), Vec::<String>::new());
}

#[test]
fn env_reads_and_a_cmp_or_default_are_read_by_name() {
    let text = "package a\n\nvar a = os.Getenv(\"API_URL\")\nvar b, ok = os.LookupEnv(\"TOKEN\")\nvar c = cmp.Or(os.Getenv(\"HOST\"), \"localhost\")\nvar d = getenv(\"NOT_ONE\")\nvar e = config.Getenv(\"NOR_THIS\")\n";
    let t = tree(text);
    let names: Vec<&str> = captures(&GO, "a.go", &t, text, cap().env_reads.unwrap())
        .iter()
        .map(|m| text_of(&m.get("name").unwrap(), text))
        .collect();
    assert_eq!(names, ["API_URL", "TOKEN", "HOST"]);
    let defaults: Vec<(&str, &str)> = captures(&GO, "a.go", &t, text, cap().env_defaults.unwrap())
        .iter()
        .map(|m| (text_of(&m.get("name").unwrap(), text), text_of(&m.get("value").unwrap(), text)))
        .collect();
    assert_eq!(defaults, [("HOST", "\"localhost\"")]);
}

#[test]
fn literals_assignments_and_comparisons_pair_what_config_in_code_reads() {
    let text = "package a\n\nconst token = \"abc\"\nvar raw = `x`\n\nfunc f() {\n\tcfg.Password = \"p\"\n\tkey := \"k\"\n\ta, b := \"1\", \"2\"\n\t_ = Config{Secret: \"s\"}\n\tif env == \"prod\" {\n\t}\n}\n";
    let t = tree(text);
    let contents: Vec<&str> = literals(cap(), &t, text).iter().map(|(a, b)| &text[*a..*b]).collect();
    assert_eq!(contents, ["abc", "x", "p", "k", "1", "2", "s", "prod"]);
    let mut pairs = Vec::new();
    let mut compared = Vec::new();
    each_node(&t, |n| {
        if let Some((k, v)) = (cap().assignment)(&n, text) {
            pairs.push((text_of(&k, text).to_owned(), text_of(&v, text).to_owned()));
        }
        if let Some((l, r)) = (cap().comparison)(&n, text) {
            compared.push((text_of(&l, text).to_owned(), text_of(&r, text).to_owned()));
        }
    });
    let want = [("token", "\"abc\""), ("raw", "`x`"), ("Password", "\"p\""), ("key", "\"k\""), ("Secret", "\"s\"")];
    assert_eq!(pairs, want.map(|(k, v)| (k.to_owned(), v.to_owned())));
    assert_eq!(compared, [("env".to_owned(), "\"prod\"".to_owned())]);
}

const DROPPED: &str = r#"package a

func f() error {
	if err := g(); err != nil {
	}
	_ = h.Close()
	_, _ = load()
	defer func() {
		recover()
	}()
	if err != nil {
		log.Printf("load: %v", err)
		return err
	}
	if closeErr != nil {
		logger.Error("close", closeErr)
		return nil, closeErr
	}
	return nil
}
"#;

#[test]
fn an_error_dropped_or_only_logged_and_returned_is_a_handler() {
    let found: Vec<(usize, Fault)> = handlers(DROPPED).into_iter().map(|(l, f, _)| (l, f)).collect();
    let want = [
        (4, Fault::Swallowed),
        (6, Fault::Swallowed),
        (7, Fault::Swallowed),
        (9, Fault::Broad),
        (11, Fault::LogRethrow),
        (15, Fault::LogRethrow),
    ];
    assert_eq!(found, want);
    assert_eq!(handlers(DROPPED)[0].2, "if err := g(); err != nil");
}

const HANDLED: &str = r#"package a

func f() error {
	if err := g(); err != nil {
		return fmt.Errorf("g: %w", err)
	}
	if err != nil {
		log.Printf("load: %v", err)
		return fmt.Errorf("load: %w", err)
	}
	if err != nil {
	} else {
		use()
	}
	if x != nil {
	}
	_ = fmt.Fprintf(w, "x")
	_ = value
	n, _ := load()
	defer func() {
		if r := recover(); r != nil {
			report(r)
		}
	}()
	return nil
}
"#;

#[test]
fn an_error_handed_on_wrapped_or_a_recover_that_is_read_is_not_a_handler() {
    assert_eq!(handlers(HANDLED), []);
}
