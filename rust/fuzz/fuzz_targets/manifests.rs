//! The manifests and alias configs a pack reads for where bare imports land
//! (`package.json`, `pyproject.toml`, `tsconfig.json` with comments and
//! trailing commas, #66). The input is a config that extends itself, a
//! sibling and a workspace package, all holding the same bytes.
#![no_main]
use libfuzzer_sys::fuzz_target;
use tidemark::lang::aliases::configs;
use tidemark::lang::packs;

const PATHS: [&str; 6] = [
    "package.json",
    "pyproject.toml",
    "tsconfig.json",
    "web/tsconfig.json",
    "web/tsconfig.base.json",
    "web/config.json",
];

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data).into_owned();
    let tree: Vec<String> = PATHS.iter().map(|p| (*p).to_owned()).collect();
    let texts = configs(&tree, &mut |_| Some(text.clone()));
    let all = texts.iter().cloned().collect();
    for manifest in packs().iter().filter_map(|p| p.caps.modules?.manifest) {
        for (path, text) in &texts {
            let _ = (manifest.read)(path, text);
            let _ = (manifest.bare)(text);
        }
        if let Some(aliases) = manifest.aliases {
            let governing: Vec<&str> = texts.iter().map(|(p, _)| p.as_str()).collect();
            let _ = (aliases.read)(&governing, &all);
        }
    }
});
