use super::*;
use crate::lang::{BASH, JAVASCRIPT, JULIA, PYTHON, Pack, compile};

/// One path per grammar of each pack: `.js`, `.ts` and `.tsx` are three.
const GRAMMARS: &[(&Pack, &[&str])] =
    &[(&JAVASCRIPT, &["a.js", "a.ts", "a.tsx"]), (&PYTHON, &["a.py"]), (&JULIA, &["a.jl"]), (&BASH, &["a.sh"])];

#[test]
fn every_query_compiles_on_every_grammar_of_its_pack() {
    for (pack, paths) in GRAMMARS {
        let cap = pack.caps.text.unwrap();
        let mut queries = vec![cap.comments];
        queries.extend(cap.env_reads);
        queries.extend(cap.env_defaults);
        queries.extend(cap.hatches.iter().filter_map(|h| match h.site {
            Site::Query(q) => Some(q),
            _ => None,
        }));
        for path in *paths {
            for q in &queries {
                assert_eq!(compile(pack, path, q), Ok(()));
            }
        }
    }
}

#[test]
fn every_comment_hatch_is_a_valid_pattern() {
    for (pack, _) in GRAMMARS {
        for h in pack.caps.text.unwrap().hatches {
            if let Site::Comment(re) = h.site {
                assert!(regex::Regex::new(re).is_ok(), "{}: {re}", h.kind);
            }
        }
    }
}

#[test]
fn a_key_collapses_whitespace_and_stops_at_eighty_characters() {
    assert_eq!(key_of("catch (e) {\n   }"), "catch (e) { }");
    assert_eq!(key_of(&"é".repeat(100)).chars().count(), 80);
}
