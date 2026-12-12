//! `.tidemark/baseline.json`, and the ratchet over whatever it accepts.
#![no_main]
use std::collections::BTreeMap;

use libfuzzer_sys::fuzz_target;
use tidemark::engine::baseline::{compare_floors, read_baseline};

fuzz_target!(|data: &[u8]| {
    let path = tidemark_fuzz::scratch().join(".tidemark/baseline.json");
    if std::fs::write(&path, data).is_err() {
        return;
    }
    if let Ok(Some(was)) = read_baseline(&path) {
        let now: BTreeMap<String, u64> = was.floors.iter().map(|(k, v)| (k.clone(), v.saturating_add(1))).collect();
        let _ = compare_floors(&now, Some(&was), None);
    }
});
