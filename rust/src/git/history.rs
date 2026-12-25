//! What each commit since a base did to each file (#94): the blob a file
//! had before the commit and after it, and those blobs' bytes. Object reads
//! only, as the rest of `git/`: `log --raw` compares trees, never runs a diff
//! driver, and prints no content.
use std::collections::BTreeMap;
use std::path::Path;

use super::exec::git;
use super::{GitError, MAX_BYTES, parse_times_listing, text};

/// One file in one commit: its blob before and after. `None` where there is
/// none — the commit added or deleted it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Touch {
    pub before: Option<String>,
    pub after: Option<String>,
}

/// The files one commit touched, by path relative to the root.
pub type Commit = BTreeMap<String, Touch>;

fn blob_id(oid: &str) -> Option<String> {
    (!oid.is_empty() && !oid.bytes().all(|b| b == b'0')).then(|| oid.to_owned())
}

/// `log -z --raw --format=%x01`: per commit, `:<modes> <old> <new> <status>`
/// then the path, each ended by a NUL.
fn parse_raw(log: &str) -> Vec<Commit> {
    log.split('\u{1}').skip(1).map(|chunk| touches(chunk.split('\0'))).collect()
}

/// One commit's `:<modes> <old> <new> <status>` and path fields.
fn touches<'a>(fields: impl Iterator<Item = &'a str>) -> Commit {
    let mut commit = Commit::new();
    let mut fields = fields.map(|f| f.trim_start_matches('\n'));
    while let Some(meta) = fields.next() {
        let Some(meta) = meta.strip_prefix(':') else { continue };
        let Some(path) = fields.next().filter(|p| !p.is_empty()) else { break };
        let ids: Vec<&str> = meta.split(' ').collect();
        let (Some(old), Some(new)) = (ids.get(2), ids.get(3)) else { continue };
        commit.insert(path.to_owned(), Touch { before: blob_id(old), after: blob_id(new) });
    }
    commit
}

/// A commit with its id and committer time: what an age is counted from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dated {
    pub id: String,
    /// Seconds since the epoch.
    pub time: i64,
    pub files: Commit,
}

/// `log -z --raw --format=%x01%H %ct`: `parse_raw`, each commit headed by its id and time.
fn parse_dated(log: &str) -> Vec<Dated> {
    let mut out = Vec::new();
    for chunk in log.split('\u{1}').skip(1) {
        let mut fields = chunk.split('\0');
        let header = fields.next().unwrap_or_default();
        let Some((id, time)) = header.split_once(' ') else { continue };
        let Ok(time) = time.trim().parse::<i64>() else { continue };
        out.push(Dated { id: id.to_owned(), time, files: touches(fields) });
    }
    out
}

/// The commits of `range` (`HEAD`, or `base..HEAD`) that touched `paths`,
/// oldest first, merges left out, each with its time. The paths are literal,
/// never a pattern.
pub fn dated_touches(root: &Path, range: &str, paths: &[&str]) -> Result<Vec<Dated>, GitError> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let mut args = vec![
        "--literal-pathspecs",
        "log",
        "-z",
        "--reverse",
        "--no-merges",
        "--no-renames",
        "--no-ext-diff",
        "--no-textconv",
        "--relative",
        "--raw",
        "--no-abbrev",
        "--format=%x01%H %ct",
        range,
        "--",
    ];
    args.extend(paths);
    Ok(parse_dated(&text(git(root, &args, None)?)?))
}

/// The newest commits up to HEAD that changed `path` (relative to root), at
/// most `most`, newest first. In a shallow clone its oldest commit is among
/// them: it stands without parents, as if it had added every file.
pub fn commits_of(root: &Path, path: &str, most: u32) -> Result<Vec<String>, GitError> {
    let count = format!("--max-count={most}");
    let args = ["--literal-pathspecs", "log", &count, "--no-renames", "--format=%H", "HEAD", "--", path];
    Ok(text(git(root, &args, None)?)?.lines().map(str::to_owned).collect())
}

/// `commit`'s committer time: the "now" an age is counted to, so a run of
/// the same commit says the same whenever it runs.
fn commit_time(root: &Path, commit: &str) -> Result<i64, GitError> {
    let out = text(git(root, &["log", "-1", "--format=%ct", commit, "--"], None)?)?;
    out.trim().parse().map_err(|_| GitError(format!("git gave no time for {commit}")))
}

/// Every commit in `commit..HEAD` that is not a merge, oldest first, with the
/// files under root it touched. A merge only repeats its parents' changes.
pub fn touches_since(root: &Path, commit: &str) -> Result<Vec<Commit>, GitError> {
    let range = format!("{commit}..HEAD");
    let args = [
        "log",
        "-z",
        "--reverse",
        "--no-merges",
        "--no-renames",
        "--no-ext-diff",
        "--no-textconv",
        "--relative",
        "--raw",
        "--no-abbrev",
        "--format=%x01",
        &range,
        "--",
        ".",
    ];
    Ok(parse_raw(&text(git(root, &args, None)?)?))
}

/// Every commit whose committer time is `from` or later that is not a merge,
/// with the files under root it touched: a window of time rather than a range
/// (#72). Exact to the second: the commits are picked here from each commit's
/// time, not by `log --since`, which stops walking at the first older commit
/// it meets and so misses one committed out of order. Only the window's
/// commits are compared with their parents.
pub fn touches_in_window(root: &Path, from: i64) -> Result<Vec<Commit>, GitError> {
    let listing = text(git(root, &["log", "--no-merges", "--format=%H %ct", "HEAD", "--"], None)?)?;
    let inside: String = parse_times_listing(&listing)
        .into_iter()
        .filter(|(_, time)| *time >= from)
        .map(|(id, _)| format!("{id}\n"))
        .collect();
    if inside.is_empty() {
        // `log --stdin` given nothing would walk HEAD.
        return Ok(Vec::new());
    }
    let args = [
        "log",
        "--stdin",
        "--no-walk",
        "-z",
        "--no-renames",
        "--no-ext-diff",
        "--no-textconv",
        "--relative",
        "--raw",
        "--no-abbrev",
        "--format=%x01",
        "--",
        ".",
    ];
    Ok(parse_raw(&text(git(root, &args, Some(inside.into_bytes()))?)?))
}

/// `cat-file --batch` output: each `<oid> blob <size>\n<bytes>\n`, or
/// `<oid> missing\n`.
fn parse_blobs(out: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, GitError> {
    let bad = || GitError("git cat-file printed something unexpected".to_owned());
    let mut blobs = BTreeMap::new();
    let mut rest = out;
    while let Some(nl) = rest.iter().position(|&b| b == b'\n') {
        let header = std::str::from_utf8(rest.get(..nl).ok_or_else(bad)?).map_err(|_| bad())?;
        let fields: Vec<&str> = header.split(' ').collect();
        let (Some(oid), Some(size)) = (fields.first(), fields.get(2).and_then(|s| s.parse::<usize>().ok())) else {
            rest = rest.get(nl + 1..).unwrap_or_default();
            continue;
        };
        let body = rest.get(nl + 1..nl + 1 + size).ok_or_else(bad)?;
        if fields.get(1) == Some(&"blob") && size as u64 <= MAX_BYTES {
            blobs.insert((*oid).to_owned(), body.to_vec());
        }
        rest = rest.get(nl + 1 + size + 1..).unwrap_or_default();
    }
    Ok(blobs)
}

/// The bytes of each blob named, by id: none over `MAX_BYTES`, none that is
/// missing (a partial clone's, which is never fetched).
pub fn blobs(root: &Path, oids: &[&str]) -> Result<BTreeMap<String, Vec<u8>>, GitError> {
    let named: Vec<&str> = oids.iter().copied().filter(|o| o.bytes().all(|b| b.is_ascii_hexdigit())).collect();
    if named.is_empty() {
        return Ok(BTreeMap::new());
    }
    let input: String = named.iter().map(|o| format!("{o}\n")).collect();
    parse_blobs(&git(root, &["cat-file", "--batch"], Some(input.into_bytes()))?)
}

/// Per path, when it was first and last committed, in seconds since the epoch.
pub type Times = BTreeMap<String, (i64, i64)>;

/// `log -z --format=%x01%ct --name-only`, newest first: per commit its time,
/// then the paths it touched. A path's first sighting is its last commit, and
/// its last sighting its first.
fn parse_times(log: &str) -> Times {
    let mut times = Times::new();
    for chunk in log.split('\u{1}').skip(1) {
        let mut fields = chunk.split('\0').map(|f| f.trim_start_matches('\n'));
        let Some(time) = fields.next().and_then(|t| t.trim().parse::<i64>().ok()) else { continue };
        for path in fields.filter(|p| !p.is_empty()) {
            times.entry(path.to_owned()).or_insert((time, time)).0 = time;
        }
    }
    times
}

/// HEAD's commit time, and when each file `globs` match was first and last
/// committed: the one source of a document's age (#87, #89, #90). The globs
/// go to git as `:(glob)` pathspecs, so it reads only those files' history.
pub fn file_times(root: &Path, globs: &[String]) -> Result<(i64, Times), GitError> {
    let now = commit_time(root, "HEAD")?;
    if globs.is_empty() {
        return Ok((now, Times::new()));
    }
    let specs: Vec<String> = globs.iter().map(|g| format!(":(glob){g}")).collect();
    let mut args: Vec<&str> =
        vec!["log", "-z", "--no-renames", "--no-ext-diff", "--no-textconv", "--relative", "--format=%x01%ct"];
    args.extend(["--name-only", "HEAD", "--"]);
    args.extend(specs.iter().map(String::as_str));
    Ok((now, parse_times(&text(git(root, &args, None)?)?)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_log_reads_each_commit_s_files_with_their_blobs_before_and_after() {
        let zero = "0".repeat(40);
        let (a, b) = ("a".repeat(40), "b".repeat(40));
        let log = format!(
            "\u{1}\0\n:000000 100644 {zero} {a} A\0x.js\0\u{1}\0\n:100644 100644 {a} {b} M\0x.js\0:100644 000000 {b} {zero} D\0y.js\0"
        );
        let got = parse_raw(&log);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0]["x.js"], Touch { before: None, after: Some(a.clone()) });
        assert_eq!(got[1]["x.js"], Touch { before: Some(a), after: Some(b.clone()) });
        assert_eq!(got[1]["y.js"], Touch { before: Some(b), after: None });
    }

    #[test]
    fn a_dated_log_heads_each_commit_with_its_id_and_time() {
        let zero = "0".repeat(40);
        let a = "a".repeat(40);
        let log = format!("\u{1}c1 1700000000\0\n:000000 100644 {zero} {a} A\0x.md\0\u{1}c2 1700086400\0");
        let got = parse_dated(&log);
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].id.as_str(), got[0].time), ("c1", 1_700_000_000));
        assert_eq!(got[0].files["x.md"], Touch { before: None, after: Some(a) });
        assert!(got[1].files.is_empty());
    }

    #[test]
    fn a_missing_blob_is_left_out_and_the_rest_are_read() {
        let out = b"aaaa missing\nbbbb blob 3\nhi\n\n";
        let got = parse_blobs(out).unwrap();
        assert_eq!(got.keys().collect::<Vec<_>>(), ["bbbb"]);
        assert_eq!(got["bbbb"], b"hi\n");
    }

    #[test]
    fn a_file_s_last_commit_is_the_newest_that_touched_it_and_its_first_the_oldest() {
        let log = "\u{1}300\0\nspecs/a.md\0\u{1}200\0\u{1}100\0\nspecs/a.md\0specs/b.md\0";
        let times: Vec<(String, (i64, i64))> = parse_times(log).into_iter().collect();
        assert_eq!(times, [("specs/a.md".to_owned(), (100, 300)), ("specs/b.md".to_owned(), (100, 100))]);
    }
}
