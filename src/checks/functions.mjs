// Where functions begin and end, per language, for `size` (#21) and every
// check that asks a function's span: the language pack's `functions`
// (src/lang/<language>-functions.mjs). Each returns [{ name, line, end, lines }]
// — 1-based first line, exclusive end line index, non-blank code lines.
import { packOf } from "../lang/index.mjs";

/** The functions of a file, or [] for a language with no finder. */
export const functionsOf = (file) => packOf(file).functions?.(file.code, file.structure) ?? [];
