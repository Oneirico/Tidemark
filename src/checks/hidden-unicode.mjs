// Characters that make a file read differently from what it is (#19):
//
//   bidi       U+202A–U+202E, U+2066–U+2069 — Trojan Source (CVE-2021-42574):
//              code that displays one way and compiles another;
//   tag        U+E0000–U+E007F — invisible, and a known carrier of hidden
//              instructions to language models;
//   invisible  zero-width and formatting characters (U+200B–U+200D, U+2060,
//              U+180E, a BOM anywhere but the start) — text a reviewer cannot
//              see in a file an agent reads as instructions.
//
// Read in every source file AND in the files agents load as instructions,
// whatever their extension. Inside a string literal, a zero-width joiner is
// usually an emoji, so `invisible` there is low; `bidi` and `tag` are high
// everywhere — a comment is exactly where Trojan Source hides them.
//
// `--accept-new` does not record these (`noAccept`): a hidden character is
// cleared by removing it, or by a waiver on its line saying why it is there.

const CLASSES = [
  { kind: "bidi", severity: "high", test: (c) => (c >= 0x202a && c <= 0x202e) || (c >= 0x2066 && c <= 0x2069) },
  { kind: "tag", severity: "high", test: (c) => c >= 0xe0000 && c <= 0xe007f },
  { kind: "invisible", severity: "medium", test: (c) => (c >= 0x200b && c <= 0x200d) || c === 0x2060 || c === 0x180e || c === 0xfeff },
];

export const DEFAULT_INSTRUCTION_FILES = [
  "AGENTS.md", "**/AGENTS.md", "CLAUDE.md", "**/CLAUDE.md", ".cursor/rules/**", ".cursorrules",
  ".github/copilot-instructions.md", ".claude/**", "**/*.mdc",
];

const hex = (c) => `U+${c.toString(16).toUpperCase().padStart(4, "0")}`;

// A byte-order mark at the very start of a file is an encoding marker, not hidden text.
const isLeadingBom = (cp, atFileStart, col) => cp === 0xfeff && atFileStart && col === 0;

/** Hidden characters on one line: [{ kind, severity, cp, col }]. `col` counts UTF-16 units, as editors do. */
export function hiddenOn(line, { atFileStart = false } = {}) {
  const out = [];
  let col = 0;
  for (const ch of line) {
    const cp = ch.codePointAt(0);
    if (cp >= 0x180e) {
      const cls = CLASSES.find((k) => k.test(cp));
      if (cls && !isLeadingBom(cp, atFileStart, col)) out.push({ kind: cls.kind, severity: cls.severity, cp, col });
    }
    col += ch.length;
  }
  return out;
}

function inString(file, i, col) {
  const code = file.code?.[i];
  const shape = file.structure?.[i];
  return code !== undefined && shape !== undefined && shape[col] === " " && code[col] !== " ";
}

function scan(file, isSource) {
  const out = [];
  file.raw.forEach((line, i) => {
    for (const h of hiddenOn(line, { atFileStart: i === 0 })) {
      const quoted = isSource && inString(file, i, h.col);
      const lowered = quoted && h.kind === "invisible";
      // A sanitiser legitimately names these characters — as escapes. Written
      // literally they still reorder what a reviewer sees around them.
      const esc = h.cp <= 0xffff ? `\\u${hex(h.cp).slice(2)}` : `\\u{${h.cp.toString(16).toUpperCase()}}`;
      const fix = quoted ? ` — if it is meant, write it as an escape (${esc})` : "";
      out.push({
        rule: h.kind, severity: lowered ? "low" : h.severity, file: file.rel, line: i + 1, key: `${h.kind}|${hex(h.cp)}`,
        noAccept: h.severity === "high",
        message: `${hex(h.cp)} (${h.kind}) at column ${h.col + 1}: ${h.kind === "bidi"
          ? "text may display differently from how it runs"
          : "invisible to a reviewer, visible to a parser or a model"}${fix}`,
      });
    }
  });
  return out;
}

export default {
  id: "hidden-unicode",
  title: "No hidden characters in code or agent instructions",
  practice: "Trojan Source (CVE-2021-42574); prompt injection through files agents load",
  description: "Bidirectional overrides, Unicode tag characters and zero-width characters — in source and in agent instruction files.",
  settings: {
    instructionFiles: {
      type: "array",
      items: { type: "string" },
      description: "Globs of non-source files agents load as instructions. Replaces the default list.",
    },
  },
  perFile: true,
  run({ files, textFiles }, settings) {
    const out = [];
    for (const file of files) out.push(...scan(file, true));
    for (const file of textFiles(settings.instructionFiles ?? DEFAULT_INSTRUCTION_FILES)) out.push(...scan(file, false));
    return out;
  },
};
