//! Git LFS pointers (#211). Git holds a few lines that name a file's content
//! by its hash, and a checkout that did not fetch the content has those lines
//! under the file's own name. They are not source: a check that read them
//! would report a file nobody wrote.

/// What a pointer says of the content it stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pointer {
    /// The content's SHA-256, in lower-case hex.
    pub sha256: String,
    pub size: u64,
}

/// A pointer is under this many bytes, by its specification.
pub const POINTER_BYTES: u64 = 1024;

/// The pointer `text` is; none when it is anything else. Every line must be
/// one a pointer has: a source file that opens as one and goes on is source.
pub fn pointer(text: &str) -> Option<Pointer> {
    if text.len() as u64 >= POINTER_BYTES {
        return None;
    }
    let mut lines = text.lines();
    // Not the address: it has changed once, and the rest of the shape is enough.
    let version = lines.next()?.strip_prefix("version https://")?;
    if !version.ends_with("/spec/v1") || version.contains(char::is_whitespace) {
        return None;
    }
    let (mut sha256, mut size) = (None, None);
    for line in lines {
        match line.split_once(' ')? {
            ("oid", id) if sha256.is_none() => sha256 = Some(id.strip_prefix("sha256:").filter(|h| is_hash(h))?),
            ("size", n) if size.is_none() => size = Some(n.parse().ok()?),
            // An extension's: `ext-0-name sha256:…`.
            (key, id) if key.starts_with("ext-") => _ = id.strip_prefix("sha256:").filter(|h| is_hash(h))?,
            _ => return None,
        }
    }
    Some(Pointer { sha256: sha256?.to_owned(), size: size? })
}

fn is_hash(hex: &str) -> bool {
    hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393";

    fn text(rest: &str) -> String {
        format!("version https://git-lfs.github.com/spec/v1\n{rest}")
    }

    #[test]
    fn a_pointer_names_its_content_by_hash_and_size() {
        let want = Some(Pointer { sha256: HASH.to_owned(), size: 12345 });
        assert_eq!(pointer(&text(&format!("oid sha256:{HASH}\nsize 12345\n"))), want);
        assert_eq!(pointer(&text(&format!("ext-0-foo sha256:{HASH}\noid sha256:{HASH}\nsize 12345"))), want);
        // A checkout that ends lines as Windows does.
        assert_eq!(pointer(&text(&format!("oid sha256:{HASH}\nsize 12345\n")).replace('\n', "\r\n")), want);
        let first = format!("version https://hawser.github.com/spec/v1\noid sha256:{HASH}\nsize 12345\n");
        assert_eq!(pointer(&first), want);
    }

    #[test]
    fn what_only_looks_like_a_pointer_is_not_one() {
        let whole = format!("oid sha256:{HASH}\nsize 12345\n");
        for not in [
            String::new(),
            "export const a = 1;\n".to_owned(),
            text(""),
            text("size 12345\n"),
            text(&format!("oid sha256:{HASH}\n")),
            text(&format!("oid sha256:{HASH}\nsize many\n")),
            text("oid sha256:4d7a\nsize 12345\n"),
            text(&format!("oid sha256:{}\nsize 12345\n", HASH.to_uppercase())),
            text(&format!("{whole}export const a = 1;\n")),
            text(&format!("{whole}size 1\n")),
            text(&format!("{whole}\n")),
            format!("// {}", text(&whole)),
            text(&format!("{whole}{}", format!("ext-0-a sha256:{HASH}\n").repeat(12))),
        ] {
            assert_eq!(pointer(&not), None, "{not}");
        }
    }
}
