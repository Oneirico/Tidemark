# Security

Tidemark runs inside other repositories' CI, so a flaw in it is a flaw in
theirs. Report one privately, never in a public issue.

## Reporting

Use GitHub's private vulnerability reporting: the **Security** tab of this
repository, then **Report a vulnerability**. Say what an attacker controls (a
scanned repository's files, a config, a pull request), what they gain, and the
version. You'll get an answer within a week.

What counts: anything that lets a scanned repository make Tidemark run a
program, reach the network, read outside the repository, or pass a finding it
should fail; and anything that lets a release binary or the Action be swapped
for another.

## Supported versions

The latest release. A fix ships as a new release; adopters move their pin to
it. The changelog says which versions a fix applies to.
