import { useState } from "react";
import { Badge } from "./components/Badge";
import { Button } from "./components/Button";
import { Card } from "./components/Card";
import { Field, Input } from "./components/Form";
import { DiagramPictogram } from "./components/pictograms";
import { Toast } from "./components/Toast";

export function App() {
  const [toastOpen, setToastOpen] = useState(false);
  return (
    <main>
      <h1>
        <DiagramPictogram /> Lisage
      </h1>
      <p>The attributed decision-diagram engine.</p>
      <Card title="Scaffold">
        <Badge tone="accent">M1-5</Badge>
        <Field label="Name">
          <Input name="name" placeholder="philosophers" />
        </Field>
        <Button onClick={() => setToastOpen(true)}>Run</Button>
      </Card>
      <Toast open={toastOpen}>The workshop lands with M8.</Toast>
    </main>
  );
}
