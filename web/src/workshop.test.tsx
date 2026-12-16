import { render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { App } from "./App";
import "./i18n";

/** The workshop gate (M5-4, issue #42): an explicit message and a
 * single login button with return to origin; the anonymous visitor
 * keeps every local function. */
test("the workshop shows one explicit login button with return to origin", async () => {
  window.history.pushState({}, "", "/workshop");
  render(<App />);
  const gate = await screen.findByTestId("workshop-login");
  expect(gate.getAttribute("href")).toBe("/auth/login?returnTo=%2Fworkshop");
  expect(gate.textContent).toBe("Log in with auth.linard.fr");
  // The explicit message, translated (the default locale is en).
  expect(
    screen.getByText(
      "The workshop opens with an account - the gallery and the offline Reader page stay open without one.",
    ),
  ).toBeDefined();
  // One login control in the workshop zone, never a wall of buttons.
  expect(screen.getAllByTestId("workshop-login")).toHaveLength(1);
});
