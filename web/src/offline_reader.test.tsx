import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { expect, test } from "vitest";

/** The offline Reader page (M5-4, issue #42): committed,
 * self-contained, opening without infrastructure - no external
 * script or stylesheet, the diagram inlined, both languages on the
 * page, no account needed to read it. */
test("the offline Reader page opens without infrastructure", () => {
  const path = fileURLToPath(new URL("../public/reader.html", import.meta.url));
  const page = readFileSync(path, "utf8");
  expect(page).toContain("<svg", "the committed diagram is inlined");
  expect(page).not.toMatch(/<script[^>]*\ssrc=/, "no external script");
  expect(page).not.toMatch(/<link[^>]*\shref=/, "no external stylesheet");
  expect(page).toContain("philosophers-n3", "the corpus cases are on the page");
  expect(page).toContain('lang="fr"', "both languages are on the page");
});
