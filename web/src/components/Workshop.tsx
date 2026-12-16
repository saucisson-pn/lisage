import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Card } from "./Card";
import { guardedJson, isMeResponse } from "./http";

type SessionState = { kind: "checking" } | { kind: "anonymous" } | { kind: "authenticated" };

/** The workshop gate (M5-4, issue #42): the anonymous visitor keeps
 * every local function - the gallery and the offline Reader page open
 * without an account - and the workshop asks for one with an explicit
 * message and a single login button, returning to the page of origin
 * after the login. The workshop surface itself lands with M8; the
 * gate holds the local-first contract from day one. */
export function Workshop() {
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
            if (!cancelled && me) setSession({ kind: "authenticated" });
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
  return (
    <main id="main">
      <h1>{t("workshop.title")}</h1>
      {session.kind === "anonymous" ? (
        <Card title={t("workshop.gate.title")}>
          <p>{t("workshop.login_required")}</p>
          <a
            data-testid="workshop-login"
            data-variant="ghost"
            href="/auth/login?returnTo=%2Fworkshop"
          >
            {t("shell.auth.login")}
          </a>
        </Card>
      ) : session.kind === "authenticated" ? (
        <Card title={t("workshop.gate.title")}>
          <p>{t("workshop.authenticated_note")}</p>
        </Card>
      ) : (
        <p>{t("shell.auth.checking")}</p>
      )}
    </main>
  );
}
