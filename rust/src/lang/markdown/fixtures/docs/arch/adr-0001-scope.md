# ADR-0001 — What the product is for

**Status:** Proposed — implemented behind a flag
**Date:** 2026-07-04
**Deciders:** the team

## Context

Invoices are written by hand. See [ADR-0002](adr-0002-storage.md) for where
they are kept, and `src/billing/` for the code.

## Decision

1. Invoices are numbered by the service in `billing.numbering`.
2. The `invoice-cli` package stays.

```sh
npm run invoices:check
```

## Consequences

- [ ] Migrate the old invoices
- [x] Number the new ones
