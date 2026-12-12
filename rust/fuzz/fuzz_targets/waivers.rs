//! In-line waivers: every other line of the input is written as a waiver, the
//! rest as code the checks find things in, so findings land on waived lines.
#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    let mut source = String::new();
    for (i, line) in text.split('\n').enumerate() {
        if i % 2 == 0 {
            source.push_str("// tidemark: allow ");
        }
        source.push_str(line);
        source.push('\n');
    }
    let blobs = tidemark_fuzz::one("src/waived.ts", source.as_bytes());
    tidemark_fuzz::run(tidemark_fuzz::defaults(), &blobs);
});
