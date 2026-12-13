use super::{drive, slashes};

#[test]
fn a_drive_letter_loses_the_uris_slash_on_windows_only() {
    assert_eq!(drive("/C:/repo/src/a.ts", true), "C:/repo/src/a.ts");
    assert_eq!(drive("/d:", true), "d:");
    // On Linux and macOS `/C:/repo` is a real path, and is left as it is.
    assert_eq!(drive("/C:/repo/src/a.ts", false), "/C:/repo/src/a.ts");
}

#[test]
fn what_only_looks_like_a_drive_is_left_alone() {
    for path in ["/repo/src/a.ts", "/CD:/x", "/1:/x", "/C:x", "C:/repo", "", "/"] {
        assert_eq!(drive(path, true), path, "{path}");
    }
}

#[test]
fn backslashes_are_separators_on_windows_and_names_elsewhere() {
    assert_eq!(slashes(r"C:\repo\src\a.py", true), "C:/repo/src/a.py");
    assert_eq!(slashes("src/a.py", true), "src/a.py");
    assert_eq!(slashes(r"odd\name.py", false), r"odd\name.py");
}
