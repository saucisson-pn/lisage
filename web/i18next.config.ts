import { defineConfig } from "i18next-cli";

// Extraction config (M1-7): `npm run i18n:extract` scans the front sources for
// t("...") calls and updates the locale dictionaries. Message codes are
// literal dot-separated strings (keySeparator off). Unused keys are kept:
// the editorial registers live in the dictionaries before any t() call
// references them (the shell UI lands in M1-12).
export default defineConfig({
  locales: ["en", "fr"],
  extract: {
    input: ["src/**/*.{ts,tsx}"],
    output: "src/i18n/locales/{{language}}/{{namespace}}.json",
    keySeparator: false,
    namespaceSeparator: false,
    removeUnusedKeys: false,
  },
});
