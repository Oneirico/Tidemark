//! The Markdown reader, and every document check over what it read.
#![no_main]
use libfuzzer_sys::fuzz_target;
use tidemark::lang::markdown::read;

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    let doc = read(&text);
    let _ = (doc.fields(), doc.field("status"), doc.headings().count(), doc.links().count(), doc.sections());
    let blobs = tidemark_fuzz::one("docs/arch/adr-0001-fuzz.md", text.as_bytes());
    tidemark_fuzz::run(tidemark_fuzz::defaults(), &blobs);
});
