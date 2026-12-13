//! A path another tool wrote, as this system names it (#45). A SARIF or
//! coverage file made on Windows says `file:///C:/repo/a.ts` or
//! `C:\repo\a.ts`; the path a run compares with is `src/a.ts`, forward
//! slashes, on every system.
use std::borrow::Cow;

/// The path part of a `file:` URI (`/C:/repo/a.ts`) as a path this system
/// opens: on Windows the slash before a drive letter goes, or `C:` would be
/// read as a folder below the current drive's root.
pub fn local(path: &str) -> &str {
    drive(path, cfg!(windows))
}

/// `path` with Windows' separators as forward slashes, on Windows; elsewhere
/// a backslash is part of a name and is left alone.
pub fn forward(path: &str) -> Cow<'_, str> {
    slashes(path, cfg!(windows))
}

fn drive(path: &str, windows: bool) -> &str {
    let b = path.as_bytes();
    let lettered = matches!(b, [b'/', l, b':', ..] if l.is_ascii_alphabetic()) && matches!(b.get(3), None | Some(b'/'));
    if windows && lettered { path.get(1..).unwrap_or(path) } else { path }
}

fn slashes(path: &str, windows: bool) -> Cow<'_, str> {
    if windows && path.contains('\\') { Cow::Owned(path.replace('\\', "/")) } else { Cow::Borrowed(path) }
}

#[cfg(test)]
mod tests;
