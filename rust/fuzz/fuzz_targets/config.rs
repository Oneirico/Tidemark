//! `.tidemark/config.json`, and a run under whatever config it accepts: each
//! check's settings are read by the check itself.
#![no_main]
use libfuzzer_sys::fuzz_target;
use tidemark::engine::config::load_config;

const SOURCE: &[u8] = b"import fs from 'fs';\nexport function f(a) { if (a) { return process.env.X; } return 1; }\n";

fuzz_target!(|data: &[u8]| {
    let root = tidemark_fuzz::scratch();
    if std::fs::write(root.join(".tidemark/config.json"), data).is_err() {
        return;
    }
    if let Ok(config) = load_config(root) {
        let mut blobs = tidemark_fuzz::one("src/a.ts", SOURCE);
        blobs.insert("README.md".to_owned(), b"# A\n\nSee [b](src/a.ts).\n".to_vec());
        tidemark_fuzz::run(config, &blobs);
    }
});
