// Weakened tests (#18). The commonest way to make a red suite green is to
// change the suite: delete a test, skip it, loosen it. `escape-hatches`
// counts skips; this counts what is left. Each test file's number of test
// definitions is a FLOOR in the baseline: it may rise freely, and a fall —
// including a deleted file, which falls to 0 — is a finding until someone
// records it with `baseline --accept-new`, in a diff a reviewer reads.
//
// Counted statically on the structure view (a test inside a string is not a
// test), once per definition — a parametrised test is one.

// What a test definition is, per language, is the pack's `tests.definitions`.
import { packOf } from "../lang/index.mjs";
import { countIn } from "../lang/spans.mjs";

export function countTests(structure, lang) {
  const re = packOf(lang).tests?.definitions;
  return re ? countIn(structure, re) : 0;
}

export default {
  id: "test-count",
  title: "Tests are not quietly removed",
  practice: "open-practices: implement-tdd, automate-test-coverage-checks; generated code passes by changing the test",
  description: "Each test file's count of test definitions is a floor: it may rise, and a fall fails until recorded.",
  perFile: true,
  run({ files }) {
    const out = [];
    for (const file of files) {
      if (!file.isTest || !packOf(file).tests?.definitions) continue;
      // A helper or fixture with no tests has nothing to lose; no floor for it.
      const value = countTests(file.structure, file.lang);
      if (value) out.push({ floor: true, file: file.rel, key: "tests", value });
    }
    return out;
  },
};
