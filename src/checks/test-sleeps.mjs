// Fixed sleeps in tests (#41). A test that waits a fixed time and then
// asserts is a race it usually wins: slow on a quiet machine, flaky on a busy
// one, and the number only ever grows ("150 ms was too short on CI"). Wait
// for the condition instead — an awaited promise, a settle hook, a selector.
//
// A zero-length wait (`asyncio.sleep(0)`, `setTimeout(r, 0)`) yields a turn of
// the event loop; it is not a sleep.
import { texts, lineAt } from "./test-text.mjs";

const NONZERO = String.raw`(?!0\s*[,)])[\w$.]+`;
const SLEEPS = {
  js: [
    new RegExp(String.raw`new\s+Promise\s*\(\s*\(?\s*([\w$]+)\s*\)?\s*=>\s*setTimeout\(\s*\1\s*,\s*(${NONZERO})\s*\)`, "g"),
    new RegExp(String.raw`\b(?:waitForTimeout|sleep|delay)\s*\(\s*(${NONZERO})\s*\)`, "g"),
    new RegExp(String.raw`\bawait\s+setTimeout\s*\(\s*(${NONZERO})\s*[,)]`, "g"),
  ],
  py: [new RegExp(String.raw`\b(?:time\.sleep|asyncio\.sleep|sleep)\s*\(\s*(${NONZERO})\s*\)`, "g")],
  jl: [new RegExp(String.raw`\bsleep\s*\(\s*(${NONZERO})\s*\)`, "g")],
};

export default {
  id: "test-sleeps",
  title: "Tests wait for conditions, not for time",
  practice: "open-practices: build-consistent-testing-strategy; a fixed sleep is a race the test usually wins",
  description: "Fixed sleeps in tests: setTimeout promises, sleep(), waitForTimeout(), time.sleep().",
  run({ files }) {
    const out = [];
    for (const file of files) {
      if (!file.isTest || !SLEEPS[file.lang]) continue;
      const t = texts(file);
      for (const re of SLEEPS[file.lang]) {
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
