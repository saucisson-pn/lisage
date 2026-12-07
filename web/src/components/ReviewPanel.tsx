import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "./Button";
import { guardedJson, isVerdictPage, type VerdictDto } from "./http";

type PanelState =
  | { kind: "loading" }
  | { kind: "anonymous" }
  | { kind: "ready"; verdicts: VerdictDto[] }
  | { kind: "error" };

/** The M3-4 review panel: lists the recorded verdicts and records new ones
 * (accept, or refuse with a mandatory reason). Any authenticated user may
 * vote; a 401 redirects to the login via the account menu, never a raw error. */
export function ReviewPanel() {
  const { t } = useTranslation();
  const [state, setState] = useState<PanelState>({ kind: "loading" });
  const [pullRequest, setPullRequest] = useState("");
  const [reason, setReason] = useState("");

  useEffect(() => {
    let cancelled = false;
    fetch("/api/verdicts", { credentials: "same-origin" })
      .then(async (response) => {
        if (cancelled) return;
        if (response.status === 401) {
          setState({ kind: "anonymous" });
        } else if (response.ok) {
          const page = await guardedJson(response, isVerdictPage);
          if (!cancelled) setState({ kind: "ready", verdicts: page?.items ?? [] });
        } else {
          setState({ kind: "error" });
        }
      })
      .catch(() => {
        if (!cancelled) setState({ kind: "error" });
      });
    return () => {
      cancelled = true;
    };
  }, []);

  if (state.kind === "loading") return <p data-testid="review-panel">{t("review.loading")}</p>;
  if (state.kind === "anonymous")
    return <p data-testid="review-panel">{t("review.login_required")}</p>;
  if (state.kind === "error") return <p data-testid="review-panel">{t("review.error")}</p>;

  const record = (verdict: "accepted" | "refused") => {
    fetch("/api/verdicts", {
      method: "POST",
      credentials: "same-origin",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        pull_request: Number(pullRequest),
        verdict,
        reason: verdict === "refused" ? reason : undefined,
      }),
    }).then((response) => {
      if (response.ok) window.location.reload();
    });
  };

  return (
    <section data-testid="review-panel">
      <h2>{t("review.title")}</h2>
      {state.verdicts.length === 0 ? (
        <p>{t("review.empty")}</p>
      ) : (
        <ul>
          {state.verdicts.map((verdict) => (
            <li key={verdict.pull_request} data-testid={`verdict-${verdict.pull_request}`}>
              {t("review.pr")}
              {verdict.pull_request} —{" "}
              {verdict.verdict === "refused" ? t("review.refused") : t("review.accepted")}
              {verdict.reason ? ` (${verdict.reason})` : ""}
            </li>
          ))}
        </ul>
      )}
      <label>
        {t("review.pr")}
        <input
          data-testid="review-pr-input"
          type="number"
          value={pullRequest}
          onChange={(event) => setPullRequest(event.target.value)}
        />
      </label>
      <label>
        {t("review.reason")}
        <input
          data-testid="review-reason-input"
          value={reason}
          onChange={(event) => setReason(event.target.value)}
          placeholder={t("review.reason.placeholder")}
        />
      </label>
      <Button onClick={() => record("accepted")}>{t("review.accept")}</Button>
      <Button variant="ghost" onClick={() => record("refused")}>
        {t("review.refuse")}
      </Button>
    </section>
  );
}
