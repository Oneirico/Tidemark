// Shell, for the checks that know a language through a pack (index.mjs
// names the capabilities). Shell has no tests, functions or dispatch Tidemark
// reads; it has comments and strings, sourced files and environment defaults.
import { relativeModule } from "./spans.mjs";

export default {
  id: "sh",
  extensions: [".sh", ".bash"],
  syntax: {
    quotes: ['"', "'"], multiline: [], line: "#", block: null, special: /["'#]/g,
    // `#` opens a comment only at the start of a word: not `$#`, `${#x}` or `a#b`.
    lineCommentAt: (src, i) => (i === 0 || /[\s;(]/.test(src[i - 1])) && src[i + 1] !== "=",
  },
  env: { reads: [] },
  modules: { imports: (line) => [...line.matchAll(/^\s*(?:source|\.)\s+["']?([^\s"']+)/g)].map((m) => m[1]), relative: relativeModule },
};
