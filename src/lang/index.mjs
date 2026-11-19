// Language packs: what Tidemark needs to know about one language, behind one
// interface — the engine (which files, how comments and strings are blanked)
// and every check alike. A caller asks the file's pack for a capability and
// skips the file when its language has none; nothing outside this directory
// compares `lang` with a literal (#44, #45). A language is added in one file.
// The bottom layer: it imports nothing of Tidemark's but itself.
//
// Every capability is optional. Regular expressions run on the structure view
// (string contents blanked) unless a member says otherwise.
//
//   id, extensions the language's name in findings, and the files that are it
//   syntax         { quotes, multiline, line, block, regex?, docstrings?,
//                  special, lineCommentAt(src, i) }: what comments.mjs blanks
//   functions(code, structure)  where functions begin and end: [{ name, line,
//                  end, lines, params, open?, close? }] — `open`/`close` the
//                  body's offsets in the joined structure view, where a line
//                  span is not exact (a callback on its caller's line)
//   health         { decisions, booleans, depths(body), conditions(body) }:
//                  decision points and boolean operators (global regexes),
//                  control-block nesting per line, and the conditions of
//                  branches and loops, on one function's body (complexity)
//   tests          { definitions, assertion?, bodies?(file) }: what a test is
//   hatches        [{ kind, re, severity, what, code? }]: escape hatches
//   env            { reads, defaults }: a variable read, and one with a fallback
//   errors(file)   broad and swallowing handlers (error-handling)
//   stubs          { notImplemented, abstractAt?, emptyBodies? } (stubs)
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
//   modules        { imports(line), relative(spec, fromRel), specifiers?,
//                  tail?, isStatic?, resolve? }: what an import names, the
//                  path a relative one is, and the graph checks' extras
//   mutate         { blockStart, guard(indent, body), discard(line) } (operators.mjs)
//   dispatch       { compare, cases, lookup, ignoreSubject }: comparisons of a
//                  subject with a tag literal, the cases of a switch/match, and
//                  table lookups keyed by a subject (tag-dispatch)
import javascript from "./javascript.mjs";
import python from "./python.mjs";
import julia from "./julia.mjs";
import shell from "./shell.mjs";

export const LANGS = Object.fromEntries([javascript, python, julia, shell].map((p) => [p.id, p]));

/** File extension -> language id, from every pack's `extensions`. */
export const EXTENSIONS = Object.fromEntries(Object.values(LANGS).flatMap((p) => (p.extensions ?? []).map((x) => [x, p.id])));

const NONE = Object.freeze({});

/** The pack for a file (or a language id); an empty one for a language no pack covers. */
export const packOf = (fileOrLang) => LANGS[typeof fileOrLang === "string" ? fileOrLang : fileOrLang.lang] ?? NONE;
