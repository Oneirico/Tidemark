# ADR-0008 — A release ships the binaries of a candidate that was tried

**Status:** Accepted
**Date:** 2026-12-15
**Deciders:** The owner (Oneirico)
**Work:** #128


## 1. Context

Until v0.9.0 the cut built a release's binaries at the moment of release, and
only from the tip of `main`. Two things followed:

- **Nobody could try the binaries first.** Their first use outside this
  repository was an adopter's.
- **A build problem froze everything.** On 2026-12-15 GitHub twice had no macOS
  runner for `release-build`, and a step that had never run on macOS failed.
  Nothing could merge meanwhile, because a build belonged to the tip of `main`.

## 2. Decision

- **A release is its newest candidate, shipped.** `vX.Y.Z-rc.K` is a tag and a
  GitHub pre-release holding the four binaries. `vX.Y.Z` takes those binaries,
  each held to the SHA-256 committed in `action.yml` at the candidate's tag.
  It builds nothing, and there is no release without a candidate.
- **A candidate belongs to the commit its build ran on**, not to `main`'s tip.
  `main` takes merges from the moment the build starts.
- **The binaries report `X.Y.Z`, not the candidate's name.** They could not be
  the same bytes otherwise. The tag carries the candidate's name, and the
  install scripts and the Action accept a binary that reports `X.Y.Z` there.
- **A job that got no runner is asked for again**, by itself. One that failed
  is not: that is a defect, and a new candidate carries its fix.
- **Numbers are never reused.** A fix goes to `main`, then into `-rc.(K+1)`.
- **A release stays a person's.** They type its version. The owner has also
  decided that an agent may cut a candidate: no adopter's pin moves to a
  pre-release by itself, and the person still chooses what is released. The
  `no-releases` hook refuses both until a person changes it, because an agent
  does not loosen a guard on itself.

## 3. Rejected

- **Rebuilding for the release.** The candidate's trial would then say nothing
  about the bytes that ship.
- **A release branch per version.** A commit on no branch, named by its tag,
  already separates a candidate from `main`.
- **Our own macOS runner.** A public repository's pull requests must not run on
  a machine of ours ([ADR-0005](adr-0005-publishing.md) §3.2).

## 4. Consequences

- A release takes at least two commands, and a trial between them.
- A candidate carries everything on `main` up to its commit, so its changelog
  section must too: the cut refuses a commit with entries under `Unreleased`.
- A pilot tries a candidate by pinning its tag, as it would a release's.
