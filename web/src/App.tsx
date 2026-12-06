import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Badge } from "./components/Badge";
import { Button } from "./components/Button";
import { Card } from "./components/Card";
import { Field, Input } from "./components/Form";
import { DiagramPictogram } from "./components/pictograms";
import { Toast } from "./components/Toast";
import { LocaleSwitcher } from "./i18n/LocaleSwitcher";

export function App() {
  const { t } = useTranslation();
  const [toastOpen, setToastOpen] = useState(false);
  return (
    <main>
      <h1>
        <DiagramPictogram /> {t("app.title")}
      </h1>
      <p>{t("app.tagline")}</p>
      <LocaleSwitcher />
      <Card title={t("scaffold.card.title")}>
        <Badge tone="accent">{t("scaffold.badge")}</Badge>
        <Field label={t("scaffold.field.name")}>
          <Input name="name" placeholder={t("scaffold.field.name.placeholder")} />
        </Field>
        <Button onClick={() => setToastOpen(true)}>{t("scaffold.run")}</Button>
      </Card>
      <Toast open={toastOpen}>{t("scaffold.toast", { milestone: "M8" })}</Toast>
    </main>
  );
}
