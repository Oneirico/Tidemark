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
        "try:\n    a()\nexcept Exception as e:\n    report(e)\n    retry()",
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

#[test]
fn python_a_broad_handler_that_cleans_up_and_reraises_handles_nothing_one_that_replaces_the_error_does() {
    // #118: the cleanup idiom; TypeScript's `catch (e) { con.close(); throw e; }` is not counted either.
    let src = "def f(path, con):\n    try:\n        con.write(path)\n    except BaseException:\n        con.close()\n        raise\n\
               def g(con):\n    try:\n        con.write()\n    except Exception as e:\n        con.close()\n        raise e\n\
               def h(con):\n    try:\n        con.write()\n    except Exception as e:\n        con.close()\n        raise WriteFailed(con) from e\n\
               def k(con):\n    try:\n        con.write()\n    except Exception:\n        con.close()\n        raise WriteFailed(con)\n\
               def m(con):\n    try:\n        con.write()\n    except Exception:\n        con.close()\n        raise WriteFailed(con) from None\n";
    assert_eq!(summary(&found(&[("a.py", src)])), ["a.py:broad-catch@22:medium", "a.py:broad-catch@28:medium"]);
    let ts = "function f(con) {\n  try {\n    con.write();\n  } catch (e) {\n    con.close();\n    throw e;\n  }\n}\n";
    assert_eq!(summary(&found(&[("a.ts", ts)])), Vec::<String>::new());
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

// Masked (#83): a handler that answers with a default reads as a real answer.
#[test]
fn a_handler_that_masks_the_failure_with_a_default_is_masked_in_every_pack() {
    let py = "try:\n    a()\nexcept Exception:\n    return []\n\
              try:\n    a()\nexcept:\n    return dict()\n";
    let ts = "try { a(); } catch { return []; }\ntry { a(); } catch (e) { return -1; }\n";
    let jl = "try\n  a()\ncatch\n  return []\nend\ntry\n  a()\ncatch e\n  0\nend\n";
    let rs = "fn f() -> Result<Vec<u8>, E> {\n    match a() {\n        Ok(v) => Ok(v),\n        Err(_) => Ok(Vec::new()),\n    }\n}\n\
              fn g() -> Result<(), E> {\n    match a() {\n        Ok(_) => {}\n        Err(e) => return Ok(()),\n    }\n    Ok(())\n}\n";
    let got = found(&[("a.py", py), ("a.ts", ts), ("a.jl", jl), ("a.rs", rs)]);
    assert_eq!(
        summary(&got),
        [
            "a.jl:masked@3:medium",
            "a.jl:masked@8:medium",
            "a.py:masked@3:high",
            "a.py:masked@7:high",
            "a.rs:masked@10:medium",
            "a.rs:masked@4:medium",
            "a.ts:masked@1:medium",
            "a.ts:masked@2:medium",
        ]
    );
    assert_eq!(got.iter().find(|f| f.file == "a.rs").map(|f| f.key.as_str()), Some("Err(_) => Ok(Vec::new())"));
}

// The nearest false positive: the error converted into a typed result the caller
// can tell from success, or a narrow handler's default for the failure it names.
#[test]
fn a_handler_that_converts_the_error_into_a_typed_result_is_not_masked() {
    let py = "try:\n    a()\nexcept KeyError:\n    return 0\n\
              try:\n    a()\nexcept Exception as e:\n    return f\"failed: {e}\"\n";
    let ts =
        "try { a(); } catch (e) { return { ok: false, error: e }; }\ntry { a(); } catch (e) { return fallback; }\n";
    let jl = "try\n  a()\ncatch e\n  return Failure(e)\nend\ntry\n  a()\ncatch e\n  \"failed: $e\"\nend\n";
    let rs = "fn f() -> Result<Option<u8>, E> {\n    match a() {\n        Ok(v) => Ok(Some(v)),\n        Err(Missing) => Ok(None),\n\
              Err(e) => Err(Wrapped::new(e)),\n    }\n}\nfn h() -> Result<(), E> {\n    match a() {\n        Ok(_) => Ok(()),\n\
              Err(e) if denied(&e) => return Ok(()),\n        Err(NotFound) => Ok(()),\n        Err(e) => Err(e),\n    }\n}\nfn g() -> Option<u8> {\n    match a() {\n        Ok(v) => Some(v),\n        Err(_) => None,\n    }\n}\n";
    let got = found(&[("a.py", py), ("a.ts", ts), ("a.jl", jl), ("a.rs", rs)]);
    // `except Exception` without a default is still the broad catch it was.
    assert_eq!(summary(&got), ["a.py:broad-catch@7:medium"]);
}

// Log-and-rethrow (#83): logged at every layer it passes, and handed on unchanged.
#[test]
fn a_handler_that_only_logs_and_rethrows_is_log_rethrow_in_every_pack() {
    let py = "try:\n    a()\nexcept ValueError as e:\n    logger.error(e)\n    raise\n\
              try:\n    a()\nexcept Exception as err:\n    logging.exception('x')\n    raise err\n";
    let ts =
        "try { a(); } catch (e) { console.error(e); throw e; }\np.catch((err) => { log.warn(err); throw err; });\n";
    let jl = "try\n  a()\ncatch e\n  @error \"x\" e\n  rethrow()\nend\ntry a() catch e; println(e); throw(e); end\n";
    let rs = "fn f() -> Result<u8, E> {\n    match a() {\n        Ok(v) => Ok(v),\n        Err(e) => {\n            log::error!(\"{e}\");\n            return Err(e);\n        }\n    }\n}\n\
              fn g() -> Result<u8, E> {\n    a().map_err(|e| {\n        warn!(\"{e}\");\n        e\n    })\n}\n";
    let got = found(&[("a.py", py), ("a.ts", ts), ("a.jl", jl), ("a.rs", rs)]);
    assert_eq!(
        summary(&got),
        [
            "a.jl:log-rethrow@3:low",
            "a.jl:log-rethrow@7:low",
            "a.py:log-rethrow@3:low",
            "a.py:log-rethrow@8:low",
            "a.rs:log-rethrow@11:low",
            "a.rs:log-rethrow@4:low",
            "a.ts:log-rethrow@1:low",
            "a.ts:log-rethrow@2:low",
        ]
    );
    let rs: Vec<&str> = got.iter().filter(|f| f.file == "a.rs").map(|f| f.key.as_str()).collect();
    assert_eq!(rs, ["Err(e) => { log::error!(\"{e}\"); return Err(e); }", "map_err(|e| { warn!(\"{e}\"); e })"]);
}

// The nearest false positive: context added before the error goes on, or a
// handler that does more than log.
#[test]
fn a_handler_that_adds_context_before_rethrowing_is_not_log_rethrow() {
    let py = "try:\n    a()\nexcept ValueError as e:\n    logger.error(e)\n    raise ConfigError('bad port') from e\n\
              try:\n    a()\nexcept ValueError as e:\n    dialog.error(e)\n    raise\n";
    let ts = "try { a(); } catch (e) { console.error(e); throw new Error('loading config', { cause: e }); }\n\
              try { a(); } catch (e) { console.error(e); cleanup(); throw e; }\n";
    let jl = "try\n  a()\ncatch e\n  @error \"x\" e\n  throw(ConfigError(\"bad port\", e))\nend\n\
              try\n  a()\ncatch e\n  error(\"x\")\n  rethrow()\nend\n";
    let rs = "fn f() -> Result<u8, E> {\n    match a() {\n        Ok(v) => Ok(v),\n        Err(e) => {\n            error!(\"{e}\");\n\
              return Err(E::context(\"port\", e));\n        }\n    }\n}\nfn g() -> Result<u8, E> {\n    a().map_err(|e| E::context(\"port\", e))\n}\n";
    assert!(found(&[("a.py", py), ("a.ts", ts), ("a.jl", jl), ("a.rs", rs)]).is_empty());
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

// A catch that gives one of its function's own answers is a decision, not masking.
// Each class is planted as a function beside one that masks, which stays.
#[test]
fn a_catch_giving_an_answer_its_function_gives_anyway_is_not_masked() {
    let masks = "async function users() {\n  try {\n    return await db.all();\n  } catch {\n    return [];\n  }\n}\n";
    let classes = [
        // The same literal on the normal path: through `?:`, `??` and `||` too.
        "function safeReturn(raw) {\n  if (!raw) return \"/\";\n  try {\n    const u = new URL(raw, base);\n    return u.pathname;\n  } catch {\n    return \"/\";\n  }\n}\n",
        "function hostOf(url) {\n  try {\n    const u = parse(url);\n    return u.ok ? u.host : \"\";\n  } catch {\n    return \"\";\n  }\n}\n",
        // Declared: the caller is made to handle the null.
        "async function engine(): Promise<Info | null> {\n  try {\n    const r = await fetch(u);\n    return await r.json();\n  } catch {\n    return null;\n  }\n}\n",
        // One of the function's reasons.
        "function problem(url: string): string | null {\n  let u;\n  try { u = check(url); } catch { return \"not a URL\"; }\n  if (u.p !== \"https:\") return \"only https\";\n  return null;\n}\n",
        // A narrow try with its reason given above the function.
        "// Storage may be unavailable; losing the preference is acceptable.\nexport function readPreference() {\n  try {\n    return normalize(store.get(KEY));\n  } catch {\n    return \"system\";\n  }\n}\n",
        // A narrow try around a parse or read of an optional source.
        "const json = (s) => { try { return JSON.parse(s); } catch { return null; } };\n",
        "const size = (f) => { try { return statSync(f).size; } catch { return 0; } };\n",
        "function tabStore() {\n  try {\n    return window.sessionStorage;\n  } catch {\n    return undefined;\n  }\n}\n",
    ];
    for class in classes {
        let src = format!("{masks}{class}");
        assert_eq!(summary(&found(&[("a.ts", &src)])), ["a.ts:masked@4:medium"], "{class}");
    }
}

// The nearest true positives: what each exemption must not reach.
#[test]
fn a_catch_whose_default_only_the_failure_gives_is_still_masked() {
    let cases = [
        // Another literal on the normal path is not the same answer; `[]` is no string.
        "function f() {\n  if (!id) return null;\n  try {\n    return all(id);\n  } catch {\n    return [];\n  }\n}\n",
        // A nested function's return is not this function's answer.
        "function f() {\n  const g = () => [];\n  try {\n    return all(g);\n  } catch {\n    return [];\n  }\n}\n",
        // A declared type without null does not admit it.
        "async function f(): Promise<Info> {\n  try {\n    return await load();\n  } catch {\n    return null;\n  }\n}\n",
        // A narrow try around a request, or a parse with more in the try, has no reason given.
        "const f = async () => {\n  try {\n    return await fetch(u);\n  } catch {\n    return null;\n  }\n};\n",
        "function f(s) {\n  try {\n    const v = JSON.parse(s);\n    return save(v);\n  } catch {\n    return 0;\n  }\n}\n",
        // A `parse` that is not the standard library's.
        "const f = (s) => { try { return schema.parse(s); } catch { return {}; } };\n",
    ];
    for case in cases {
        let got = summary(&found(&[("a.ts", case)]));
        assert_eq!(got.len(), 1, "{case}: {got:?}");
        assert!(got[0].starts_with("a.ts:masked@"), "{case}: {got:?}");
    }
}
