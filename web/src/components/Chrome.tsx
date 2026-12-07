import { Component, type ReactNode, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { currentTheme, THEME_CHANGED_EVENT, toggleTheme, type Theme } from "../theme";

/** The brand logo, switching between the light and dark variants (M1-12). */
export function Logo() {
  const theme = useThemeWatcher();
  const src = theme === "dark" ? "/logos/lisage-logo-dark.svg" : "/logos/lisage-logo-light.svg";
  return <img src={src} alt="" width={120} height={56} data-testid="logo" />;
}

/** Theme toggle: persists the choice; default is the system preference. */
export function ThemeToggle() {
  const { t } = useTranslation();
  const [theme, setTheme] = useState<Theme>(currentTheme());
  return (
    <button
      type="button"
      data-variant="ghost"
      aria-label={t("shell.theme.toggle")}
      onClick={() => setTheme(toggleTheme())}
    >
      {theme === "dark" ? t("shell.theme.light") : t("shell.theme.dark")}
    </button>
  );
}

/** Skip link to the main content (a11y, M1-12). */
export function SkipLink() {
  const { t } = useTranslation();
  return (
    <a className="skip-link" href="#main">
      {t("shell.skip_link")}
    </a>
  );
}

/** Branded 404 page (M1-12). */
export function NotFound() {
  const { t } = useTranslation();
  return (
    <main>
      <h1>{t("shell.not_found.title")}</h1>
      <p>{t("shell.not_found.body")}</p>
    </main>
  );
}

/** Branded error fallback, translated like every other user-facing string. */
function ErrorFallback() {
  const { t } = useTranslation();
  return (
    <main>
      <h1>Lisage</h1>
      <p role="alert">{t("shell.error.title")}</p>
      <p>{t("shell.error.body")}</p>
    </main>
  );
}

/** Class-based error boundary (M1-12): a crash renders a branded error, never a blank page. */
export class ErrorBoundary extends Component<{ children: ReactNode }, { failed: boolean }> {
  state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  componentDidCatch(error: unknown, info: unknown) {
    // The cause is preserved and logged, never swallowed.
    console.error("lisage: uncaught render error", error, info);
  }
  render() {
    if (this.state.failed) {
      return <ErrorFallback />;
    }
    return this.props.children;
  }
}

/** Follows theme changes on <html> (the class is the source of truth). */
function useThemeWatcher(): Theme {
  const [theme, setTheme] = useState<Theme>(currentTheme());
  useEffect(() => {
    const onChange = () => setTheme(currentTheme());
    const observer = new MutationObserver(onChange);
    observer.observe(document.documentElement, { attributes: true, attributeFilter: ["class"] });
    window.addEventListener(THEME_CHANGED_EVENT, onChange);
    return () => {
      observer.disconnect();
      window.removeEventListener(THEME_CHANGED_EVENT, onChange);
    };
  }, []);
  return theme;
}
