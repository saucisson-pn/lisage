import i18n from "i18next";
import ICU from "i18next-icu";
import { initReactI18next } from "react-i18next";
import en from "./locales/en/translation.json";
import fr from "./locales/fr/translation.json";

export const SUPPORTED_LOCALES = ["en", "fr"] as const;
export type Locale = (typeof SUPPORTED_LOCALES)[number];
export const DEFAULT_LOCALE: Locale = "en";
export const LOCALE_STORAGE_KEY = "lisage-locale";

function storage(): Storage | null {
  return typeof localStorage === "undefined" ? null : localStorage;
}

/** Type guard: is this string one of the supported locales? */
export function isLocale(value: string): value is Locale {
  return (SUPPORTED_LOCALES as readonly string[]).includes(value);
}

function storedLocale(): Locale {
  const stored = storage()?.getItem(LOCALE_STORAGE_KEY) ?? "";
  return isLocale(stored) ? stored : DEFAULT_LOCALE;
}

export const initialLocale: Locale = storedLocale();

void i18n
  .use(ICU)
  .use(initReactI18next)
  .init({
    resources: {
      en: { translation: en },
      fr: { translation: fr },
    },
    lng: initialLocale,
    fallbackLng: DEFAULT_LOCALE,
    supportedLngs: [...SUPPORTED_LOCALES],
    // Message codes are literal dot-separated strings (stable codes), not
    // nested paths: keySeparator off keeps lookups deterministic.
    keySeparator: false,
    nsSeparator: false,
    interpolation: { escapeValue: false },
  });

// The document language always follows the active locale (M1-12 a11y).
i18n.on("languageChanged", (locale) => {
  document.documentElement.lang = locale;
});
document.documentElement.lang = i18n.language;

export default i18n;
