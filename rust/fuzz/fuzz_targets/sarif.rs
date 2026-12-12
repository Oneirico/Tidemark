//! An `--import`ed SARIF log. The repository holds one file, so a result that
//! names it has a source line to key on.
#![no_main]
use libfuzzer_sys::fuzz_target;
use tidemark::engine::sarif::import_sarif;

fuzz_target!(|data: &[u8]| {
    let root = tidemark_fuzz::scratch();
    let log = root.join("import.sarif");
    let ok = std::fs::write(root.join("a.py"), b"x = 1\ny = eval(x)\n").is_ok() && std::fs::write(&log, data).is_ok();
    if ok {
        let _ = import_sarif(root, &[log], &tidemark_fuzz::defaults());
    }
});
