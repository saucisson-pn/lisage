import { useTranslation } from "react-i18next";
import { Button } from "../components/Button";
import { LOCALE_STORAGE_KEY, isLocale, type Locale } from "./index";

export function LocaleSwitcher() {
  const { t, i18n } = useTranslation();
  const current: Locale = isLocale(i18n.language) ? i18n.language : "en";
  const next: Locale = current === "en" ? "fr" : "en";
  return (
    <Button
      variant="ghost"
      onClick={() => {
        void i18n.changeLanguage(next);
        if (typeof localStorage !== "undefined") {
          localStorage.setItem(LOCALE_STORAGE_KEY, next);
        }
      }}
    >
      {t("app.locale.switch")}
    </Button>
  );
}
