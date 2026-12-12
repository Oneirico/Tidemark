//! Each language pack on arbitrary bytes, through every check. The first byte
//! picks the file's extension, so one corpus reaches every grammar.
#![no_main]
use libfuzzer_sys::fuzz_target;

const PATHS: [&str; 10] = [
    "src/a.ts",
    "src/a.tsx",
    "src/a.js",
    "src/a.py",
    "src/a.jl",
    "src/a.sh",
    "src/a.rs",
    "tests/a.test.ts",
    "tests/test_a.py",
    "a.md",
];

fuzz_target!(|data: &[u8]| {
    let Some((&pick, rest)) = data.split_first() else { return };
    let path = PATHS.get(usize::from(pick) % PATHS.len()).copied().unwrap_or("src/a.ts");
    // Lossy, so most inputs are read as source rather than dropped as binary;
    // the raw bytes are tried too, under a second name.
    let mut blobs = tidemark_fuzz::one(path, String::from_utf8_lossy(rest).as_bytes());
    blobs.insert(format!("raw/{path}"), rest.to_vec());
    tidemark_fuzz::run(tidemark_fuzz::defaults(), &blobs);
});
