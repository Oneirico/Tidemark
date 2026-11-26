use serde_json::json;

use super::*;
use crate::checks::escape_hatches::testkit::{run, summary};

fn found(files: &[(&str, &str)]) -> Vec<Finding> {
    run(&ErrorHandling, files, json!({}))
}

#[test]
fn python_broad_and_swallowed_is_high_documented_is_lower_a_narrow_return_none_is_fine() {
    let src = [
        "try:\n    a()\nexcept Exception:\n    pass",
        "try:\n    a()\nexcept Exception:  # optional cache, absence is normal\n    return None",
        "try:\n    a()\nexcept KeyError:\n    return None",
        "try:\n    a()\nexcept Exception as e:\n    log(e)\n    raise",
    ]
    .join("\n");
    let got = found(&[("a.py", &src)]);
    assert_eq!(summary(&got), ["a.py:broad-catch@15:medium", "a.py:swallowed@3:high", "a.py:swallowed@7:medium"]);
    assert_eq!(got[0].key, "except Exception:");
    assert!(got[0].message.contains("(`pass`)"), "{}", got[0].message);
}

#[test]
fn python_bare_tuple_and_narrow_handlers() {
    let src = "try:\n    a()\nexcept:\n    ...\n\
               try:\n    a()\nexcept (KeyError, BaseException) as e:\n    continue\n\
               try:\n    a()\nexcept KeyError:\n    pass\n\
               try:\n    a()\nexcept ValueError:\n    continue\n";
    assert_eq!(
        summary(&found(&[("a.py", src)])),
        ["a.py:swallowed@11:medium", "a.py:swallowed@3:high", "a.py:swallowed@7:high"]
    );
}

// The JavaScript read only the first line of the body: `pass` followed by real
// work was swallowing. The tree sees the whole body; a handler that does
// something after a `pass` is not empty.
#[test]
fn a_body_that_goes_on_after_pass_is_not_swallowing() {
    let src = "try:\n    a()\nexcept KeyError:\n    pass\n    log()\n";
    assert!(found(&[("a.py", src)]).is_empty());
}

#[test]
fn a_handler_in_a_string_is_text() {
    let src = "s = '''\ntry:\n    a()\nexcept Exception:\n    pass\n'''\nt = \"try { a(); } catch {}\"\n";
    assert!(found(&[("a.py", src), ("a.ts", "const t = 'try { a(); } catch {}';\n")]).is_empty());
}

#[test]
fn javascript_and_julia_empty_catches() {
    let ts = "try { a(); } catch {}\np.catch(() => {});\nconst b = await r.json().catch(() => null);\n\
              try { a(); } catch (e) {\n}\ntry { a(); } catch (e) { log(e); }\n";
    let got = found(&[("a.ts", ts), ("b.jl", "try\n  a()\ncatch\nend\n")]);
    let got: Vec<String> = got.iter().map(|f| format!("{}@{}:{}", f.file, f.line, f.severity.as_str())).collect();
    assert_eq!(got, ["a.ts@1:medium", "a.ts@2:medium", "a.ts@3:low", "a.ts@4:medium", "b.jl@3:medium"]);
}

#[test]
fn javascript_keys_name_the_handler_not_its_receiver() {
    let got = found(&[("a.js", "fetch(u).then(f)\n  .catch(function () {});\ntry { a(); } catch (e) {\n}\n")]);
    let keys: Vec<(&str, u32)> = got.iter().map(|f| (f.key.as_str(), f.line)).collect();
    assert_eq!(keys, [(".catch(function () {})", 2), ("catch (e) { }", 3)]);
}

#[test]
fn a_documented_javascript_catch_is_one_step_lower() {
    let got = found(&[("a.js", "try { a(); } catch { /* best effort */ }\np.catch(() => {}); // fire and forget\n")]);
    assert_eq!(summary(&got), ["a.js:swallowed@1:low", "a.js:swallowed@2:low"]);
}

#[test]
fn javascript_handlers_that_do_something_pass() {
    let src = "p.catch((e) => log(e));\np.catch(report);\np.then(() => {});\ntry { a(); } catch (e) { throw e; }\n";
    assert!(found(&[("a.ts", src)]).is_empty());
}

// The JavaScript gave Julia no documented-lower; a reason on the handler is a
// reason in every language, so it lowers here too.
#[test]
fn julia_a_named_or_nothing_catch_is_swallowed_a_body_is_not() {
    let src = "try a() catch e; nothing end\ntry\n  a()\ncatch e\nend\n\
               try\n  a()\ncatch\n  @warn \"x\"\nend\ntry\n  a()\ncatch # retried by the caller\nend\n";
    let got = found(&[("a.jl", src)]);
    assert_eq!(summary(&got), ["a.jl:swallowed@13:low", "a.jl:swallowed@1:medium", "a.jl:swallowed@4:medium"]);
}

#[test]
fn test_files_are_not_read() {
    assert!(
        found(&[("a.test.ts", "try { a(); } catch {}\n"), ("test/a.py", "try:\n  a()\nexcept:\n  pass\n")]).is_empty()
    );
}

#[test]
fn settings_are_refused() {
    let mut s = Map::new();
    s.insert("strict".into(), json!(true));
    assert_eq!(ErrorHandling.validate(&s), Err("strict: unknown setting".to_owned()));
}
