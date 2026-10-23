// Language packs: what a check needs to know about one language, behind one
// interface. A check asks the file's pack for a capability and skips the file
// when its language has none. It does not branch on `file.lang` itself
// (#44, the rule `tag-dispatch` enforces), so a language is added in one file.
//
// Every capability is optional. Regular expressions run on the structure view
// (string contents blanked) unless a member says otherwise.
//
//   statementEnd   the character that ends a statement outside brackets, besides a newline (";" in JS)
//   code           { assertStart, assign, loop }: where assertions, assignments
//                  and loops start (test-text.mjs)
//   reads          { read, negated, expressionFunctions?(t) }: reading a file
//                  as text, an assertion that says "does not contain", and
//                  helpers the function finder cannot see (source-pins)
//   gates          { sites: [{ re, end(structure, from) }], envMark(expr, mark),
//                  runsWhenSet?, gated(file, t, at, line), imports(line) }
//                  (dark-tests)
//   equality(as, t, args)  the two sides of an equality assertion, or null
//   golden         { cond, write }: a test that writes its expected file when
//                  it is missing (test-tautology)
//   sleeps         [regex]: fixed waits (test-sleeps)
//   modules        { specifiers(line), tail(spec) }: what an import names, and
//                  how a non-relative one maps to a path (test-only-code)
//   mutate         { blockStart, guard(indent, body), discard(line) } (operators.mjs)
//   dispatch       { compare, cases, lookup, ignoreSubject }: comparisons of a
//                  subject with a tag literal, the cases of a switch/match, and
//                  table lookups keyed by a subject (tag-dispatch)
import javascript from "./javascript.mjs";
import python from "./python.mjs";
import julia from "./julia.mjs";

export const LANGS = { js: javascript, py: python, jl: julia };

const NONE = Object.freeze({});

/** The pack for a file (or a language id); an empty one for a language no pack covers. */
export const packOf = (fileOrLang) => LANGS[typeof fileOrLang === "string" ? fileOrLang : fileOrLang.lang] ?? NONE;
