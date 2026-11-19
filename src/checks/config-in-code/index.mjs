import { makeClassifier, scanLine } from "./rules.mjs";

export default {
  id: "config-in-code",
  title: "Configuration kept out of code",
  practice: "12-factor III (Config); open-practices: separate-config-from-code",
  description:
    "Endpoints, credentials and environment names written into code, and env reads that silently fall back to a deploy-specific value.",
  perFile: true,
  run({ files, config }) {
    const classify = makeClassifier(config.ownDomains);
    const out = [];
    for (const file of files) {
      if (file.isTest) continue;
      file.code.forEach((line, i) => {
        for (const f of scanLine(line, file.lang, classify)) out.push({ ...f, file: file.rel, line: i + 1 });
      });
    }
    return out;
  },
};
