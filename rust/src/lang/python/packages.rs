//! Which distribution a Python import names (see ../packages.rs).
use crate::lang::packages::{Packages, Registry};

mod stdlib;

pub(in crate::lang) static PACKAGES: Packages = Packages {
    registry: Registry::Python,
    names,
    // `import pkg` is the repository's own `pkg/` or `pkg.py` on its path.
    local_names: true,
    // `try: import ujson` / `except ImportError:`: an optional dependency.
    local: Some(
        r#"(try_statement body: (block) @guarded (except_clause) @handler
  (#match? @handler "ImportError|ModuleNotFoundError|^except\\s*:"))"#,
    ),
};

/// Imports whose distribution is named otherwise, among the most installed;
/// a dotted key is matched before its first segment alone.
const ALIASES: &[(&str, &[&str])] = &[
    ("Bio", &["biopython"]),
    ("Crypto", &["pycryptodome", "pycrypto"]),
    ("Cryptodome", &["pycryptodomex"]),
    ("MySQLdb", &["mysqlclient"]),
    ("OpenSSL", &["pyopenssl"]),
    ("PIL", &["pillow"]),
    ("_pytest", &["pytest"]),
    ("attr", &["attrs"]),
    ("bs4", &["beautifulsoup4"]),
    ("corsheaders", &["django-cors-headers"]),
    ("cv2", &["opencv-python", "opencv-python-headless", "opencv-contrib-python"]),
    ("debug_toolbar", &["django-debug-toolbar"]),
    ("dns", &["dnspython"]),
    ("environ", &["django-environ"]),
    ("faiss", &["faiss-cpu", "faiss-gpu"]),
    ("fitz", &["pymupdf"]),
    ("gi", &["pygobject"]),
    ("git", &["gitpython"]),
    ("github", &["pygithub"]),
    ("google.protobuf", &["protobuf"]),
    ("googleapiclient", &["google-api-python-client"]),
    ("grpc", &["grpcio"]),
    ("grpc_health", &["grpcio-health-checking"]),
    ("mpl_toolkits", &["matplotlib"]),
    ("pkg_resources", &["setuptools"]),
    ("psycopg2", &["psycopg2-binary"]),
    ("pywintypes", &["pywin32"]),
    ("rest_framework", &["djangorestframework"]),
    ("skimage", &["scikit-image"]),
    ("sklearn", &["scikit-learn"]),
    ("storages", &["django-storages"]),
    ("telegram", &["python-telegram-bot"]),
    ("umap", &["umap-learn"]),
    ("websocket", &["websocket-client"]),
    ("win32api", &["pywin32"]),
    ("win32con", &["pywin32"]),
    ("wx", &["wxpython"]),
    ("xdist", &["pytest-xdist"]),
    ("yaml", &["pyyaml"]),
];

/// `pkg.mod` is `pkg`'s, declared by that name or one of the usual others:
/// `python-pkg`, `pypkg`, `pkg-py`, `pkg-python`; a namespace package's
/// (`google.cloud.storage`) by its dotted parts joined
/// (`google-cloud-storage`), or by any of its family (`pkg-*`: an extra of
/// `livekit-agents` brings `livekit.plugins`). A relative import, the
/// standard library and what `protoc` generates (`x_pb2`) name none.
fn names(target: &str) -> Vec<String> {
    let parts: Vec<&str> = target.split('.').collect();
    let head = parts.first().copied().unwrap_or_default();
    let generated = head.ends_with("_pb2") || head.ends_with("_pb2_grpc");
    if head.is_empty() || generated || stdlib::MODULES.contains(&head) {
        return Vec::new();
    }
    let mut out = vec![head.to_owned()];
    let two = parts.get(..2).map(|p| p.join("."));
    for key in two.iter().map(String::as_str).chain([head]) {
        if let Some((_, dists)) = ALIASES.iter().find(|(k, _)| *k == key) {
            out.extend(dists.iter().map(|d| (*d).to_owned()));
        }
    }
    let spellings = [format!("python-{head}"), format!("py{head}"), format!("py-{head}"), format!("{head}-py")];
    out.extend(spellings.into_iter().chain([format!("{head}-python"), format!("{head}-*")]));
    for end in 2..=parts.len().min(3) {
        out.extend(parts.get(..end).map(|p| p.join("-")));
    }
    out
}
