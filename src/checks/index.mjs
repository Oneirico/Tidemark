// The registry. A check is { id, title, practice, description, run(ctx, settings) }
// and `run` returns findings { rule, severity, file, line, key, message, measure? }.
// `key` identifies the finding without its line number — it is what the
// baseline remembers — so it names WHAT was found, not where.
import configInCode from "./config-in-code/index.mjs";
import env from "./env.mjs";
import escapeHatches from "./escape-hatches.mjs";
import size from "./size.mjs";
import errorHandling from "./error-handling.mjs";
import layers from "./layers.mjs";
import calls from "./calls.mjs";
import hiddenUnicode from "./hidden-unicode.mjs";
import testCount from "./test-count.mjs";

export const CHECKS = [configInCode, env, escapeHatches, size, errorHandling, layers, calls, hiddenUnicode, testCount];
