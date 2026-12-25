//! `contextlib.suppress(Exception)` (#167): graded as `except Exception: pass`
//! is, however it is imported, and passed when narrow or not contextlib's.
use serde_json::json;

use super::ErrorHandling;
use crate::checks::escape_hatches::testkit::{run, summary};

fn found(src: &str) -> Vec<String> {
    summary(&run(&ErrorHandling, &[("a.py", src)], json!({})))
}

#[test]
fn a_broad_suppress_is_swallowed_high_by_every_import_form() {
    let sources = [
        "import contextlib\nwith contextlib.suppress(Exception):\n    a()\n",
        "import contextlib as c\nwith c.suppress(BaseException):\n    a()\n",
        "from contextlib import suppress\nwith suppress(Exception):\n    a()\n",
        "from contextlib import closing, suppress as quiet\nwith quiet(KeyError, Exception):\n    a()\n",
        "from contextlib import *\nwith suppress((KeyError, Exception)):\n    a()\n",
        "from contextlib import suppress\nwith suppress(*(KeyError, Exception)):\n    a()\n",
        "from contextlib import suppress\nwith open(p) as f, suppress(Exception) as s:\n    a()\n",
        "from contextlib import suppress\nwith (suppress(Exception), open(p) as f):\n    a()\n",
    ];
    for src in sources {
        assert_eq!(found(src), ["a.py:swallowed@2:high"], "{src}");
    }
    let nested =
        "import contextlib\nasync def f():\n    async with lock, contextlib.suppress(Exception):\n        a()\n";
    assert_eq!(found(nested), ["a.py:swallowed@3:high"]);
    let local = "def f():\n    from contextlib import suppress\n    with suppress(Exception):\n        a()\n";
    assert_eq!(found(local), ["a.py:swallowed@3:high"]);
}

#[test]
fn it_is_graded_as_the_except_form_is_a_stated_intent_included() {
    let head = "from contextlib import suppress\n";
    let pairs = [
        ("with suppress(Exception):\n    a()\n", "try:\n    a()\nexcept Exception:\n    pass\n", "high"),
        (
            "with suppress(Exception):  # the cache is optional\n    a()\n",
            "try:\n    a()\nexcept Exception:  # the cache is optional\n    pass\n",
            "medium",
        ),
        (
            "with suppress(Exception):\n    # the cache is optional\n    a()\n",
            "try:\n    a()\nexcept Exception:\n    # the cache is optional\n    pass\n",
            "medium",
        ),
        (
            "with suppress(Exception):\n    a()  # the cache is optional\n",
            "try:\n    a()\nexcept Exception:\n    pass  # the cache is optional\n",
            "medium",
        ),
    ];
    for (with, except, severity) in pairs {
        for src in [format!("{head}{with}"), except.to_owned()] {
            let got = found(&src);
            assert_eq!(got.len(), 1, "{src}");
            assert!(got[0].contains(":swallowed@") && got[0].ends_with(severity), "{src}: {got:?}");
        }
    }
    // A comment deeper in the block is about the work, not about the errors.
    let deep = "with suppress(Exception):\n    a()\n    b()  # then b\n";
    assert_eq!(found(&format!("{head}{deep}")), ["a.py:swallowed@2:high"]);
}

#[test]
fn the_key_is_the_call_whatever_stands_beside_it() {
    let src = "import contextlib\nwith open(p) as f, contextlib.suppress(\n    Exception,\n):\n    a()\n";
    let got = run(&ErrorHandling, &[("a.py", src)], json!({}));
    assert_eq!(got[0].key, "contextlib.suppress( Exception, )");
    assert!(got[0].message.contains("discards every exception"), "{}", got[0].message);
}

#[test]
fn a_narrow_suppress_and_one_that_is_not_contextlibs_pass() {
    let sources = [
        "import contextlib\nwith contextlib.suppress(FileNotFoundError):\n    a()\n",
        "from contextlib import suppress\nwith suppress(KeyError, ValueError):\n    a()\n",
        "from contextlib import suppress\nwith suppress(*ERRORS):\n    a()\n",
        "from contextlib import suppress\nwith suppress():\n    a()\n",
        "import contextlib\nwith contextlib.closing(Exception):\n    a()\n",
        // Another's `suppress`, in a file that uses contextlib for something else.
        "import contextlib\n@contextlib.contextmanager\ndef suppress(kind):\n    yield\nwith suppress(Exception):\n    a()\n",
        "import contextlib\nfrom tools import suppress\nwith suppress(Exception):\n    a()\n",
        "import contextlib\nimport warnings\nwith warnings.suppress(Exception):\n    a()\n",
        "from contextlib import suppress\ndef f(suppress):\n    with suppress(Exception):\n        a()\n",
        "from contextlib import suppress\ndef f():\n    suppress = report\n    with suppress(Exception):\n        a()\n",
        "from contextlib import suppress\ndef suppress(kind):\n    return kind\nwith suppress(Exception):\n    a()\n",
        "import contextlib\nwith suppress(Exception):\n    a()\n",
        "s = '''\nfrom contextlib import suppress\nwith suppress(Exception):\n    a()\n'''\n",
    ];
    for src in sources {
        assert_eq!(found(src), Vec::<String>::new(), "{src}");
    }
}

#[test]
fn a_name_is_read_in_its_own_scope() {
    // A fallback for the import, a method, and another function's own name.
    let fallback = "try:\n    from contextlib import suppress\nexcept ImportError:\n    from old import suppress\n\
                    with suppress(Exception):\n    a()\n";
    assert_eq!(found(fallback), ["a.py:swallowed@5:high"]);
    let class = "from contextlib import suppress\nclass C:\n    def suppress(self): ...\n    def g(self):\n        \
                 with suppress(Exception):\n            a()\n";
    assert_eq!(found(class), ["a.py:swallowed@5:high"]);
    let other = "from contextlib import suppress\ndef f(suppress): ...\nwith suppress(Exception):\n    a()\n";
    assert_eq!(found(other), ["a.py:swallowed@3:high"]);
}

#[test]
fn a_test_file_is_not_read() {
    let src = "from contextlib import suppress\nwith suppress(Exception):\n    a()\n";
    assert!(run(&ErrorHandling, &[("test/a.py", src)], json!({})).is_empty());
}
