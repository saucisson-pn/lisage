// i18n completeness gate (M1-7): both locales carry the same stable message
// codes, no empty message, and ICU placeholders match across locales.
// Runs in `make check` via the web-i18n target; zero dependencies.
/* global console, process */
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const webRoot = join(dirname(fileURLToPath(import.meta.url)), "..");
const localesDir = join(webRoot, "src", "i18n", "locales");
const LOCALES = ["en", "fr"];
const REGISTERS = ["novice", "bdd"];

function placeholders(message) {
  return [...message.matchAll(/\{(\w+)\}/g)].map((match) => match[1]).sort();
}

const problems = [];
const catalogs = {};
for (const locale of LOCALES) {
  const path = join(localesDir, locale, "translation.json");
  try {
    catalogs[locale] = JSON.parse(readFileSync(path, "utf8"));
  } catch (error) {
    problems.push(`${locale}/translation.json: unreadable or invalid JSON: ${error.message}`);
  }
}

if (problems.length === 0) {
  const [reference, ...others] = LOCALES.map((locale) => Object.keys(catalogs[locale]).sort());
  for (const locale of others.length ? LOCALES.slice(1) : []) {
    const keys = Object.keys(catalogs[locale]).sort();
    for (const missing of reference.filter((key) => !keys.includes(key))) {
      problems.push(`${locale}: missing message code '${missing}' present in ${LOCALES[0]}`);
    }
    for (const extra of keys.filter((key) => !reference.includes(key))) {
      problems.push(`${locale}: message code '${extra}' has no counterpart in ${LOCALES[0]}`);
    }
  }
  for (const [locale, catalog] of Object.entries(catalogs)) {
    for (const [key, message] of Object.entries(catalog)) {
      if (message.trim() === "") {
        problems.push(`${locale}: empty message for '${key}'`);
      }
      const referenceMessage = catalogs[LOCALES[0]][key];
      if (referenceMessage !== undefined) {
        const here = placeholders(message).join(",");
        const there = placeholders(referenceMessage).join(",");
        if (here !== there) {
          problems.push(
            `${locale}: ICU placeholders [${here}] for '${key}' do not match ${LOCALES[0]} [${there}]`,
          );
        }
      }
    }
  }
  for (const [locale, catalog] of Object.entries(catalogs)) {
    for (const register of REGISTERS) {
      const prefix = `register.${register}.`;
      if (!Object.keys(catalog).some((key) => key.startsWith(prefix))) {
        problems.push(`${locale}: editorial register '${register}' missing from the dictionary`);
      }
    }
  }
}

if (problems.length > 0) {
  for (const problem of problems) {
    console.error(`i18n: ${problem}`);
  }
  console.error(`i18n: ${problems.length} problem(s) - the dictionaries are incomplete.`);
  process.exit(1);
}
console.log(`i18n: ${LOCALES.length} locales, ${Object.keys(catalogs[LOCALES[0]]).length} message codes each, registers [${REGISTERS.join(", ")}] - complete.`);
