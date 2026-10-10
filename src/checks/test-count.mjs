// Weakened tests (#18). The commonest way to make a red suite green is to
// change the suite: delete a test, skip it, loosen it. `escape-hatches`
// counts skips; this counts what is left. Each test file's number of test
// definitions is a FLOOR in the baseline: it may rise freely, and a fall —
// including a deleted file, which falls to 0 — is a finding until someone
// records it with `baseline --accept-new`, in a diff a reviewer reads.
//
// Counted statically on the structure view (a test inside a string is not a
// test), once per definition — a parametrised test is one.

const DEFINITIONS = {
  // it(…), test(…), it.each(…)(…), test.concurrent(…) — not describe(): a group is not a test.
  js: /(?:^|[^\w.$])(?:it|test)(?:\.(?:each\s*(?:\([^)]*\)|`)|concurrent|serial|failing|skip|only|todo))*\s*\(/g,
  py: /^\s*(?:async\s+)?def\s+test\w*\s*\(/g,
  // A Julia test is an assertion macro; @testset only groups them.
  jl: /@test(?:_throws|_logs|_warn|_nowarn|_broken|_skip)?\b(?!set)/g,
};

export function countTests(structure, lang) {
  const re = DEFINITIONS[lang];
  if (!re) return 0;
  let n = 0;
  for (const line of structure) n += (line.match(re) ?? []).length;
  return n;
}

export default {
  id: "test-count",
  title: "Tests are not quietly removed",
  practice: "open-practices: implement-tdd, automate-test-coverage-checks; generated code passes by changing the test",
  description: "Each test file's count of test definitions is a floor: it may rise, and a fall fails until recorded.",
  run({ files }) {
    const out = [];
    for (const file of files) {
      if (!file.isTest || !DEFINITIONS[file.lang]) continue;
      // A helper or fixture with no tests has nothing to lose; no floor for it.
      const value = countTests(file.structure, file.lang);
      if (value) out.push({ floor: true, file: file.rel, key: "tests", value });
    }
    return out;
  },
};
