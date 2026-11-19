// Fixed sleeps in tests (#41). A test that waits a fixed time and then
// asserts is a race it usually wins: slow on a quiet machine, flaky on a busy
// one, and the number only ever grows ("150 ms was too short on CI"). Wait
// for the condition instead — an awaited promise, a settle hook, a selector.
//
// A zero-length wait (`asyncio.sleep(0)`, `setTimeout(r, 0)`) yields a turn of
// the event loop; it is not a sleep.
import { texts, lineAt } from "./test-text.mjs";
import { packOf } from "../lang/index.mjs";

export default {
  id: "test-sleeps",
  title: "Tests wait for conditions, not for time",
  practice: "open-practices: build-consistent-testing-strategy; a fixed sleep is a race the test usually wins",
  description: "Fixed sleeps in tests: setTimeout promises, sleep(), waitForTimeout(), time.sleep().",
  perFile: true,
  run({ files }) {
    const out = [];
    for (const file of files) {
      const sleeps = packOf(file).sleeps;
      if (!file.isTest || !sleeps) continue;
      const t = texts(file);
      for (const re of sleeps) {
        for (const m of t.structure.matchAll(re)) {
          const what = t.code.slice(m.index, m.index + m[0].length).replace(/\s+/g, " ");
          out.push({ rule: "fixed-sleep", severity: "low", file: file.rel, line: lineAt(t.starts, m.index), key: what,
            message: `a fixed sleep (${what}) — wait for the condition it stands in for` });
        }
      }
    }
    return out;
  },
};
