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

/** Runtime guard for the /api/me payload (TS profile II.2: Response.json()
 * is any, so every HTTP entry goes through a type guard). */
function isMeResponse(value: unknown): value is { subject: string } {
  return (
    typeof value === "object" &&
    value !== null &&
    typeof (value as { subject?: unknown }).subject === "string"
  );
}

/** Runtime guard for the /auth/logout payload. */
function isLogoutResponse(value: unknown): value is { end_session_url?: string } {
  if (typeof value !== "object" || value === null) return false;
  const url = (value as { end_session_url?: unknown }).end_session_url;
  return url === undefined || typeof url === "string";
}

/** Parse a JSON response through a type guard; null when the shape is wrong. */
async function guardedJson<T>(response: Response, guard: (value: unknown) => value is T): Promise<T | null> {
  const value: unknown = await response.json();
  return guard(value) ? value : null;
}

export type SessionState =
  | { kind: "checking" }
  | { kind: "anonymous" }
  | { kind: "authenticated"; subject: string };

/** Account menu (M3-3): /api/me decides; 401 means anonymous, never a raw
 * error - the front offers the login redirect (returnTo = current page). */
export function AccountMenu() {
  const { t } = useTranslation();
  const [session, setSession] = useState<SessionState>({ kind: "checking" });
  useEffect(() => {
    let cancelled = false;
    fetch("/api/me", { credentials: "same-origin" })
      .then((response) => {
        if (cancelled) return;
        if (response.status === 401) {
          setSession({ kind: "anonymous" });
        } else if (response.ok) {
          guardedJson(response, isMeResponse).then((me) => {
            if (!cancelled && me) setSession({ kind: "authenticated", subject: me.subject });
          });
        } else {
          setSession({ kind: "anonymous" });
        }
      })
      .catch(() => {
        if (!cancelled) setSession({ kind: "anonymous" });
      });
    return () => {
      cancelled = true;
    };
  }, []);
  if (session.kind === "checking") {
    return <span data-testid="account-menu">{t("shell.auth.checking")}</span>;
  }
  if (session.kind === "anonymous") {
    const returnTo = encodeURIComponent(window.location.pathname + window.location.search);
    return (
      <a data-testid="login-link" data-variant="ghost" href={`/auth/login?returnTo=${returnTo}`}>
        {t("shell.auth.login")}
      </a>
    );
  }
  return (
    <span data-testid="account-menu">
      <span data-testid="account-subject">{session.subject}</span>{" "}
      <button
        type="button"
        data-variant="ghost"
        onClick={() => {
          fetch("/auth/logout", { method: "POST", credentials: "same-origin" })
            .then((response) => (response.ok ? guardedJson(response, isLogoutResponse) : null))
            .then((body) => {
              if (body?.end_session_url) {
                window.location.href = body.end_session_url;
              } else {
                window.location.reload();
              }
            });
        }}
      >
        {t("shell.auth.logout")}
      </button>
    </span>
  );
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
