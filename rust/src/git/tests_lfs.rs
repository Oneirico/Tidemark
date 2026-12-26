//! Files kept in Git LFS (#211): a commit holds the pointer.
use super::sha256::sha256;
use super::tests::{Repo, set};
use super::{changed_since, read_tree};

const OLD: &str = "export const a = 1;\n";
const NEW: &str = "export const a = 2;\n";

fn pointer(content: &str) -> String {
    format!(
        "version https://git-lfs.github.com/spec/v1\noid sha256:{}\nsize {}\n",
        sha256(content.as_bytes()),
        content.len()
    )
}

/// `content` where Git LFS keeps it, under the name of `named`'s hash.
fn keep(r: &Repo, named: &str, content: &str) {
    let hash = sha256(named.as_bytes());
    r.write(&format!(".git/lfs/objects/{}/{}/{hash}", &hash[..2], &hash[2..4]), content);
}

#[test]
fn a_fetched_file_is_unchanged_when_it_is_what_the_commit_points_to() {
    let r = Repo::new();
    let start = r.commit(&[("same.js", &pointer(OLD)), ("edited.js", &pointer(OLD)), ("plain.js", OLD)]);
    r.write("same.js", OLD);
    r.write("edited.js", NEW); // the size it had, other bytes
    r.write("plain.js", "export const a = 11;\n");
    let all = set(&["same.js", "edited.js", "plain.js"]);
    assert_eq!(changed_since(&r.0, &start, &all).unwrap(), set(&["edited.js", "plain.js"]));
    // From a subdirectory too.
    let start = r.commit(&[("sub/s.js", &pointer(OLD))]);
    r.write("sub/s.js", OLD);
    assert_eq!(changed_since(&r.0.join("sub"), &start, &set(&["s.js"])).unwrap(), set(&[]));
}

#[test]
fn a_commit_is_read_with_the_content_it_points_to_where_that_was_fetched() {
    let r = Repo::new();
    let was = pointer(OLD);
    r.commit(&[("same.js", &was), ("edited.js", &was), ("unfetched.js", &was), ("plain.js", OLD)]);
    r.write("same.js", OLD);
    r.write("edited.js", NEW);
    // Not kept by Git LFS: the file on disk is all there is to go by.
    let tree = read_tree(&r.0, "HEAD").unwrap();
    assert_eq!(tree["same.js"], OLD.as_bytes());
    assert_eq!(tree["edited.js"], was.as_bytes(), "what it was cannot be known");
    assert_eq!(tree["plain.js"], OLD.as_bytes());
    // Something else under that name is not believed.
    keep(&r, OLD, NEW);
    assert_eq!(read_tree(&r.0, "HEAD").unwrap()["edited.js"], was.as_bytes());
    keep(&r, OLD, OLD);
    let tree = read_tree(&r.0, "HEAD").unwrap();
    assert_eq!(tree["edited.js"], OLD.as_bytes());
    assert_eq!(tree["unfetched.js"], was.as_bytes(), "unread today, so unread then");
}
