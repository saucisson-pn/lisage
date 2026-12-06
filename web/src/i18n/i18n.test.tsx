import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import i18n, { LOCALE_STORAGE_KEY, SUPPORTED_LOCALES } from "./index";

const REGISTER_KEY_PREFIX = "register.";
const EDITORIAL_REGISTERS = ["bdd", "novice"];
import en from "./locales/en/translation.json";
import fr from "./locales/fr/translation.json";
import { App } from "../App";
import { LocaleSwitcher } from "./LocaleSwitcher";

afterEach(cleanup);

test("every locale carries the same stable message codes", () => {
  const enKeys = Object.keys(en).sort();
  const frKeys = Object.keys(fr).sort();
  expect(frKeys).toEqual(enKeys);
});

test("both editorial registers live in the dictionaries", () => {
  for (const locale of [en, fr] as const) {
    const keys = Object.keys(locale);
    const registers = [...new Set(keys.filter((key) => key.startsWith(REGISTER_KEY_PREFIX)).map((key) => key.split(".")[1]))].sort();
    expect(registers).toEqual(EDITORIAL_REGISTERS);
  }
});

test("the app renders fully in French when the locale is fr - no mixed page", async () => {
  await i18n.changeLanguage("fr");
  render(<App />);
  expect(screen.getByText("Le moteur de diagrammes de décision attribués.")).toBeDefined();
  expect(screen.getByRole("button", { name: "Exécuter" })).toBeDefined();
  expect(screen.queryByText("The attributed decision-diagram engine.")).toBeNull();
  await i18n.changeLanguage("en");
});

test("supported locales are exactly en and fr, en default", () => {
  expect([...SUPPORTED_LOCALES]).toEqual(["en", "fr"]);
  expect(i18n.options.fallbackLng).toEqual(["en"]);
});

test("document language follows the active locale", async () => {
  await i18n.changeLanguage("fr");
  expect(document.documentElement.lang).toBe("fr");
  await i18n.changeLanguage("en");
  expect(document.documentElement.lang).toBe("en");
});

test("the locale switcher persists the choice in localStorage", async () => {
  const store = new Map<string, string>();
  vi.stubGlobal("localStorage", {
    getItem: (key: string) => store.get(key) ?? null,
    setItem: (key: string, value: string) => void store.set(key, value),
  });
  await i18n.changeLanguage("en");
  render(<LocaleSwitcher />);
  fireEvent.click(screen.getByRole("button"));
  expect(store.get(LOCALE_STORAGE_KEY)).toBe("fr");
  expect(document.documentElement.lang).toBe("fr");
  vi.unstubAllGlobals();
  await i18n.changeLanguage("en");
});
