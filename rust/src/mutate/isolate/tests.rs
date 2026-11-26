#![cfg(unix)]
use super::*;

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn repo() -> Dir {
    static N: AtomicU32 = AtomicU32::new(0);
    let d = std::env::temp_dir().join(format!(
        "tidemark-isolate-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&d);
    for (rel, body) in
        [("src/a.js", "a();\n"), (".git/HEAD", "ref\n"), ("node_modules/m/index.js", "m\n"), ("vendor/v.js", "v\n")]
    {
        let p = d.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    }
    std::os::unix::fs::symlink("a.js", d.join("src/link.js")).unwrap();
    Dir(d)
}

#[test]
fn the_copy_leaves_out_git_links_dependencies_and_copies_the_rest() {
    let r = repo();
    let copy = isolate(&r.0, &["vendor".to_owned()]).unwrap();
    assert!(!copy.dir.join(".git").exists());
    assert_eq!(std::fs::read_to_string(copy.dir.join("src/a.js")).unwrap(), "a();\n");
    for linked in ["node_modules", "vendor"] {
        assert!(std::fs::symlink_metadata(copy.dir.join(linked)).unwrap().file_type().is_symlink(), "{linked}");
    }
    // A link in the repository stays a link, pointing where it pointed.
    assert_eq!(std::fs::read_link(copy.dir.join("src/link.js")).unwrap(), PathBuf::from("a.js"));
    // The nearest case: a directory not named is copied, not linked.
    assert!(!std::fs::symlink_metadata(copy.dir.join("src")).unwrap().file_type().is_symlink());
    let dir = copy.dir.clone();
    drop(copy);
    assert!(!dir.exists(), "the copy is removed");
    assert!(r.0.join("node_modules/m/index.js").exists(), "what a link points at stays");
}

#[test]
fn a_planted_file_restores_byte_for_byte_and_the_original_is_never_written() {
    let r = repo();
    let mut copy = isolate(&r.0, &[]).unwrap();
    copy.plant("src/a.js", "if (false) a();\n").unwrap();
    copy.plant("src/a.js", "b();\n").unwrap();
    assert_eq!(std::fs::read_to_string(copy.dir.join("src/a.js")).unwrap(), "b();\n");
    copy.restore("src/a.js").unwrap();
    assert_eq!(std::fs::read_to_string(copy.dir.join("src/a.js")).unwrap(), "a();\n");
    assert_eq!(std::fs::read_to_string(r.0.join("src/a.js")).unwrap(), "a();\n");
}

#[test]
fn a_file_reached_through_a_link_is_refused() {
    let r = repo();
    let mut copy = isolate(&r.0, &[]).unwrap();
    assert!(copy.plant("node_modules/m/index.js", "x").is_err());
    assert!(copy.plant("src/link.js", "x").is_err());
    assert_eq!(std::fs::read_to_string(r.0.join("node_modules/m/index.js")).unwrap(), "m\n");
}
