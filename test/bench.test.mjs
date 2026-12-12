import assert from "node:assert/strict";
import { test } from "node:test";

import { checkIds, summary } from "../scripts/bench.mjs";

test("summary takes the median of an odd and of an even number of runs", () => {
  assert.deepEqual(summary([30, 10, 20]), { runs: 3, median: 20, min: 10, max: 30 });
  assert.deepEqual(summary([4, 1, 3, 2]), { runs: 4, median: 2.5, min: 1, max: 4 });
  assert.equal(summary([1.26]).median, 1.3);
});

test("summary refuses no runs rather than reporting NaN", () => {
  assert.throws(() => summary([]), /no runs/);
});

test("checkIds reads each entry's id, not its indented description", () => {
  const listing = "parse            Files that do not parse\n                 A file with errors.\n\nsize             Size\n";
  assert.deepEqual(checkIds(listing), ["parse", "size"]);
});
