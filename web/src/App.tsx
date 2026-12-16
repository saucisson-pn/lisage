import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Badge } from "./components/Badge";
import { Button } from "./components/Button";
import { Card } from "./components/Card";
import { AccountMenu, ErrorBoundary, Logo, NotFound, SkipLink, ThemeToggle } from "./components/Chrome";
import { ReviewPanel } from "./components/ReviewPanel";
import { Workshop } from "./components/Workshop";
import { Field, Input } from "./components/Form";
import { DiagramPictogram } from "./components/pictograms";
import { Toast } from "./components/Toast";
import { LocaleSwitcher } from "./i18n/LocaleSwitcher";

function Home() {
  const { t } = useTranslation();
  const [toastOpen, setToastOpen] = useState(false);
  const [running, setRunning] = useState(false);
  return (
    <main id="main">
      <h1>
        <DiagramPictogram /> {t("app.title")}
      </h1>
      <p>{t("app.tagline")}</p>
      <Card title={t("scaffold.card.title")}>
        <Badge tone="accent">{t("scaffold.badge")}</Badge>
        <Field label={t("scaffold.field.name")}>
          <Input name="name" placeholder={t("scaffold.field.name.placeholder")} />
        </Field>
        <Button
          loading={running}
          onClick={() => {
            setRunning(true);
            setToastOpen(true);
            setRunning(false);
          }}
        >
          {t("scaffold.run")}
        </Button>
      </Card>
      <Card title={t("localfirst.card.title")}>
        <p>{t("localfirst.intro")}</p>
        <p>
          <a href="/workshop">{t("localfirst.workshop_link")}</a>
        </p>
        <p>
          <a href="/reader.html">{t("localfirst.offline_reader_link")}</a>
        </p>
      </Card>
      <Toast open={toastOpen}>{t("scaffold.toast", { milestone: "M8" })}</Toast>
    </main>
  );
}

export function App() {
  const { t } = useTranslation();
  // Minimal pathname routing: / is the shell, anything else is the branded 404.
  const path = typeof window === "undefined" ? "/" : window.location.pathname;
  return (
    <ErrorBoundary>
      <SkipLink />
      <header>
        <Logo />
        <ThemeToggle />
        <LocaleSwitcher />
        <AccountMenu />
      </header>
      {path === "/" ? (
        <Home />
      ) : path === "/review" ? (
        <ReviewPanel />
      ) : path === "/workshop" ? (
        <Workshop />
      ) : (
        <NotFound />
      )}
      <div aria-live="polite" id="aria-live-region" className="visually-hidden">
        {t("shell.aria_live")}
      </div>
    </ErrorBoundary>
  );
}
