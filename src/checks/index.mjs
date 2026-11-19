// The registry. A check is { id, title, practice, description, run(ctx, settings) }
// and `run` returns findings { rule, severity, file, line, key, message, measure? }.
// `key` identifies the finding without its line number — it is what the
// baseline remembers — so it names WHAT was found, not where. `perFile: true`
// says a file's findings depend on that file alone, so `--changed` (#52) may
// give the check only the changed files; a check without it reads the whole
// repository and is left to the full run.
import configInCode from "./config-in-code/index.mjs";
import env from "./env.mjs";
import escapeHatches from "./escape-hatches.mjs";
import size from "./size.mjs";
import complexity from "./complexity.mjs";
import errorHandling from "./error-handling.mjs";
import layers from "./layers.mjs";
import calls from "./calls.mjs";
import hiddenUnicode from "./hidden-unicode.mjs";
import testCount from "./test-count.mjs";
import testAssertions from "./test-assertions.mjs";
import cycles from "./cycles.mjs";
import stubs from "./stubs.mjs";
import sourcePins from "./source-pins.mjs";
import darkTests from "./dark-tests.mjs";
import testTautology from "./test-tautology.mjs";
import testSleeps from "./test-sleeps.mjs";
import testOnlyCode from "./test-only-code.mjs";
import tagDispatch from "./tag-dispatch.mjs";

export const CHECKS = [
  configInCode, env, escapeHatches, size, complexity, errorHandling, layers, calls, cycles,
  hiddenUnicode, testCount, testAssertions, stubs, sourcePins, darkTests, testTautology, testSleeps,
  testOnlyCode, tagDispatch,
];
