import { render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { Badge } from "./Badge";
import { Button } from "./Button";
import { Toast } from "./Toast";

test("button renders its label", () => {
  render(<Button>Run</Button>);
  expect(screen.getByRole("button", { name: "Run" })).toBeDefined();
});

test("badge renders its text", () => {
  render(<Badge tone="accent">M1-5</Badge>);
  expect(screen.getByText("M1-5")).toBeDefined();
});

test("toast renders nothing when closed", () => {
  const { container } = render(<Toast open={false}>hidden</Toast>);
  expect(container.firstChild).toBeNull();
});
