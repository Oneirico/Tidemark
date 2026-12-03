# ADR-0005 — Tidemark is published for outside adopters

**Status:** Accepted
**Date:** 2026-12-02
**Deciders:** Owner (Oneirico)
**Amends:** [ADR-0001](adr-0001-tidemark.md) §2.5 (when to publish, and its
criteria)
**Work:** #173

## 1. Context

ADR-0001 §2.5 wrote Tidemark to be publishable but kept it private until three
things held: it has gated at least two products for a quarter; fewer than
~10 % of its findings were waived as false positives; there is outside
interest. Publishing was to be a licence choice and a visibility change, each
recorded. The licence is the subject of #170 (Apache-2.0, copyright Oneirico);
this record is the visibility change.

On 2026-12-02 the owner decided the Tidemark site is for outside adopters. An
outsider cannot follow it today: the repository is private, so another
organisation can neither run the Action nor download a release. The site and
the product disagree until Tidemark is published.

Where the criteria stand on 2026-12-02:

| Criterion | State |
|---|---|
| Two products gated for a quarter | The first pilot's CI gates every pull request since 2026-11-30 (#15). The second committed its baseline on 2026-11-27 and runs Tidemark in its pre-push check. A quarter from then is the end of February 2027 |
| Waiver rate under ~10 % | Not yet counted; #15 counts the first pilot's first month around 2026-12-30 |
| Outside interest | None measured. A private repository cannot attract it, so this criterion waits on the publishing it gates |

## 2. Decision

Publish once the waiver rate is known and below ~10 %, and the prerequisites in
§3 are done. Don't wait for the full quarter or for measured outside interest.

- **The waiver rate stays the bar.** It is the measure of whether the rules are
  right (ADR-0001 §5), and false positives are what a stranger meets first.
- **Outside interest is dropped as a criterion.** Nobody outside can show
  interest in a repository they can't see; the site is how interest is sought.
- **The quarter is dropped.** It protected adopters from churn. Released tags,
  pinned by checksum, already do that: an adopter moves only when they move the
  pin, and the changelog says what each version asks of them.

Publishing makes the existing repository public. A fresh repository without
history is the fallback, only if §3.3's review finds something that must not be
published and cannot be removed. Adopters already pin the Action as
`Oneirico/tidemark@<tag>`, and a new repository would break every pin.

Making the repository public stays a person's step, as releases are
(docs/releasing.md).

## 3. Prerequisites

### 3.1 The licence

#170 merged: `LICENSE`, `NOTICE` and the manifests say Apache-2.0.

### 3.2 No public pull request runs on our own runners

`.github/workflows/ci.yml` runs every pull request on a self-hosted
runner. In a public repository, a pull request from a fork would run
its own code there. Before publishing:

- Pull-request CI moves to GitHub-hosted runners (the Linux arm64 and x64
  images), which hold nothing of ours.
- `release-build.yml` moves to GitHub-hosted runners too, one per platform
  (#3): the self-hosted runners serve private repositories only. It runs only
  from a dispatch on `main`, which a person starts.
- The repository requires approval before a first-time contributor's workflow
  runs.

### 3.3 What becomes public, reviewed

Making the repository public publishes its issues, pull requests, comments and
history, not only `main`. **No other Oneirico product, repository or piece of
infrastructure is named in what is published** (owner, 2026-12-02): a pilot is
"a pilot", the runners are "the self-hosted runners". Before publishing:

- the files on `main` name none (done in #181);
- the issues and pull requests are read for product names, customer data,
  internal addresses and findings about another product's security, and edited;
- the history is scanned for a secret ever committed (gitleaks over every
  commit; none found, #176).

Commit messages and earlier versions of files also name products, and editing
`main` does not change them. Whether the history is published as it is, or the
fresh-repository fallback in §2 is taken, is decided before publishing (#176).

### 3.4 A way to report a vulnerability, and a stance on contributions

- A security policy names how to report a vulnerability privately (GitHub's
  private vulnerability reporting) and what versions are supported: the latest
  release.
- A contribution guide says whether outside pull requests are accepted. They
  come in under Apache-2.0 §5, with no separate agreement. It also points
  contributors to AGENTS.md's rules, which already hold for everyone.

### 3.5 The site, and the Action, from outside

- The Action works for a public caller without `source: true`. The release
  assets and `action.yml`'s checksums are what it downloads.
- The site's Get-started steps are checked once from an organisation that is not
  Oneirico's, before it says they work.

## 4. Options considered

| Option | Outcome |
|---|---|
| Stay private | Rejected: the owner chose outside adopters, and a private repository can't have any |
| Wait for all three of ADR-0001's criteria | Rejected: outside interest can't arise before publishing, so the wait has no end |
| Publish now, before the waiver rate is known | Rejected: the first thing a stranger judges is false positives, and the measure of them is four weeks away |
| **Waiver rate known, prerequisites done, then publish this repository** | Chosen |
| Publish a fresh repository without history | Fallback only: it breaks every adopter's `Oneirico/tidemark@<tag>` pin, and loses the issues that explain each rule |

## 5. Consequences

- Publishing is expected in January 2027: after #15's count, if the rate is
  under ~10 %, and after §3.
- If the rate is ~10 % or more, the rules with the most waivers are fixed first.
  This record then takes effect at the next count.
- Once public, issues and pull requests are visible to everyone. Findings about
  another product's security go to that product's own repository, not here.
- `src/sweep/` is published with the rest. It holds no credential, only the code
  that uses one, and the sweep stays Oneirico's tool. The site doesn't offer it
  to adopters.
