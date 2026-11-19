// Fail loudly, at the right layer. Two rules:
//
//   broad-catch  `except Exception`, a bare `except:` — catches the bug along
//                with the failure it meant to handle;
//   swallowed    a handler that does nothing: `except …: pass`, an empty
//                `catch {}`, `.catch(() => {})`, Julia's `catch; end`. The
//                error is gone and so is the evidence.
//
// A linter's own suppression (`# noqa: BLE001`) does not waive these: that
// comment is exactly the habit this check counts. Use `tidemark: allow`.
// A handler whose author wrote down why (a comment on the handler or in its
// body) is still counted, one severity lower: documented, not hidden.

// How each language writes a handler is its pack's `errors` (src/lang/<language>-errors.mjs).
import { packOf } from "../lang/index.mjs";

export default {
  id: "error-handling",
  title: "Errors fail loudly",
  practice: "Fail closed; open-practices: treat-broken-builds-like-outages (in code: never hide a failure)",
  description: "Broad exception handlers and handlers that swallow the error.",
  perFile: true,
  run({ files }) {
    const out = [];
    for (const file of files) {
      if (file.isTest) continue;
      for (const f of packOf(file).errors?.(file) ?? []) out.push({ ...f, file: file.rel });
    }
    return out;
  },
};
