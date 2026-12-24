//! The stylesheet reader (#141), as a `.css` file and as a page with `<style>`
//! blocks and as code with CSS in its strings (#151), and the check over what it read.
#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    for path in ["src/a.css", "src/a.astro", "src/a.html", "src/a.tsx"] {
        let blobs = tidemark_fuzz::one(path, text.as_bytes());
        tidemark_fuzz::run(tidemark_fuzz::defaults(), &blobs);
    }
});
