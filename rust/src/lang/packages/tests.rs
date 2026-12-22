use std::time::Duration;

use super::*;
use crate::lang::modules::packages_of;
use crate::lang::{compile, pack_of, packs, parse};

fn names(path: &str, target: &str) -> Vec<String> {
    let packages = pack_of(path).unwrap().caps.modules.unwrap().packages.unwrap();
    (packages.names)(target)
}

fn heads(path: &str, text: &str) -> Vec<String> {
    let pack = pack_of(path).unwrap();
    let parsed = parse(pack, path, text, Duration::from_secs(5));
    packages_of(pack, path, parsed.tree.as_ref().unwrap(), text).into_iter().map(|i| i.names[0].clone()).collect()
}

#[test]
fn every_local_query_compiles_on_every_grammar_of_its_pack() {
    for pack in packs() {
        let Some(query) = pack.caps.modules.and_then(|m| m.packages).and_then(|p| p.local) else { continue };
        for ext in pack.extensions {
            assert_eq!(compile(pack, &format!("a{ext}"), query), Ok(()));
        }
    }
}

#[test]
fn javascript_names_the_package_and_its_types() {
    assert_eq!(names("a.ts", "lodash/fp"), ["lodash", "@types/lodash"]);
    assert_eq!(names("a.ts", "@scope/pkg/x"), ["@scope/pkg", "@types/scope__pkg"]);
    for none in [
        "./a",
        "/abs",
        "#internal",
        "node:fs",
        "fs",
        "fs/promises",
        "virtual:x",
        "raw!./x",
        "@/x",
        "~/x",
        "$lib/x",
        "@scope",
    ] {
        assert_eq!(names("a.ts", none), Vec::<String>::new(), "{none}");
    }
}

#[test]
fn python_names_the_distribution_and_its_usual_spellings() {
    assert!(names("a.py", "yaml.constructor").contains(&"pyyaml".to_owned()));
    assert!(names("a.py", "google.protobuf.message").contains(&"protobuf".to_owned()));
    assert!(names("a.py", "google.cloud.storage").contains(&"google-cloud-storage".to_owned()));
    assert!(names("a.py", "dateutil").contains(&"python-dateutil".to_owned()));
    assert!(names("a.py", "nats").contains(&"nats-py".to_owned()));
    assert!(names("a.py", "livekit.plugins.silero").contains(&"livekit-*".to_owned()));
    for none in [".sib", "..up.x", "os.path", "__future__", "tomllib", "service_pb2", "service_pb2_grpc"] {
        assert_eq!(names("a.py", none), Vec::<String>::new(), "{none}");
    }
}

#[test]
fn rust_and_julia_name_the_first_segment() {
    assert_eq!(names("a.rs", "serde_json::Value"), ["serde_json"]);
    for none in ["std::fs", "core::fmt", "crate::a", "self::b", "super::c", "$crate::d", "Self::e"] {
        assert_eq!(names("a.rs", none), Vec::<String>::new(), "{none}");
    }
    assert_eq!(names("a.jl", "DataFrames.DataFrame"), ["DataFrames"]);
    for none in ["LinearAlgebra", "Base.Iterators", "..Sub", "inner.jl", "sub/x.jl"] {
        assert_eq!(names("a.jl", none), Vec::<String>::new(), "{none}");
    }
}

#[test]
fn a_name_the_file_binds_and_a_handled_import_are_no_package() {
    let rust = "use crate::lang::{self, modules};\nuse a::b as c;\nmod m;\nuse serde_json;\nfn f() { lang::x(); modules::y(); c::z(); m::w(); serde_json::v(); }\n";
    assert_eq!(heads("a.rs", rust), ["a", "serde_json", "serde_json"]);
    let python = "try:\n    import ujson\nexcept ImportError:\n    ujson = None\ntry:\n    import fastjson\nexcept ValueError:\n    pass\n";
    assert_eq!(heads("a.py", python), ["fastjson"]);
    assert_eq!(heads("a.js", "try { require('opt'); } catch {}\nrequire('need');\n"), ["need"]);
    assert_eq!(heads("a.jl", "module Inner\nend\nusing Inner, Flux\n"), ["Flux"]);
    assert_eq!(heads("a.sh", "source ./lib.sh\n"), Vec::<String>::new());
}
