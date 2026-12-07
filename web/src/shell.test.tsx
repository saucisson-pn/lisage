import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { App } from "./App";
import { Button } from "./components/Button";
import { ErrorBoundary, Logo, NotFound } from "./components/Chrome";
import { applyTheme, initialTheme, systemTheme, THEME_STORAGE_KEY, toggleTheme } from "./theme";
import "./i18n";

afterEach(cleanup);

function stubMatchMedia(dark: boolean) {
  vi.stubGlobal("matchMedia", (query: string) => ({
    matches: dark && query.includes("dark"),
    media: query,
  }));
}

test("theme defaults to the system preference and persists on toggle", () => {
  const store = new Map<string, string>();
  vi.stubGlobal("localStorage", {
    getItem: (key: string) => store.get(key) ?? null,
    setItem: (key: string, value: string) => void store.set(key, value),
  });
  stubMatchMedia(true);
  expect(systemTheme()).toBe("dark");
  expect(initialTheme()).toBe("dark");
  applyTheme("dark");
  applyTheme(toggleTheme());
  expect(store.get(THEME_STORAGE_KEY)).toBe("light");
  expect(document.documentElement.classList.contains("light")).toBe(true);
  vi.unstubAllGlobals();
  document.documentElement.classList.remove("light", "dark");
});

test("the logo switches between the light and dark variants with the theme", async () => {
  applyTheme("light");
  const { rerender } = render(<Logo />);
  expect(screen.getByTestId("logo").getAttribute("src")).toContain("light");
  applyTheme("dark");
  await new Promise((resolve) => setTimeout(resolve, 0));
  rerender(<Logo />);
  expect(screen.getByTestId("logo").getAttribute("src")).toContain("dark");
  applyTheme("light");
  document.documentElement.classList.remove("light", "dark");
});

test("unknown paths render the branded 404", () => {
  window.history.replaceState({}, "", "/no-such-page");
  render(<App />);
  expect(screen.getByText("Page not found")).toBeDefined();
  window.history.replaceState({}, "", "/");
});

test("the shell has a skip link and a live aria-live region", () => {
  render(<App />);
  expect(screen.getByText("Skip to main content").getAttribute("href")).toBe("#main");
  const region = document.getElementById("aria-live-region");
  expect(region?.getAttribute("aria-live")).toBe("polite");
  // A live region must stay in the accessibility tree: `hidden` would make it inert.
  expect(region?.hasAttribute("hidden")).toBe(false);
  expect(region?.classList.contains("visually-hidden")).toBe(true);
});

test("the error boundary renders a branded error and logs the cause", () => {
  const Bomb = () => {
    throw new Error("boom");
  };
  const errorSpy = vi.spyOn(console, "error").mockImplementation(() => {});
  render(
    <ErrorBoundary>
      <Bomb />
    </ErrorBoundary>,
  );
  expect(screen.getByRole("alert").textContent).toContain("Something went wrong");
  // The caught error must reach the logs, not be swallowed.
  expect(errorSpy.mock.calls.some((call) => call.some((arg) => arg instanceof Error && arg.message === "boom"))).toBe(true);
  vi.restoreAllMocks();
});

test("NotFound is branded", () => {
  render(<NotFound />);
  expect(screen.getByRole("heading", { name: "Page not found" })).toBeDefined();
});

test("a loading button is disabled and shows the busy label", () => {
  render(<Button loading>Run</Button>);
  const button = screen.getByRole("button", { name: "…" });
  expect(button.getAttribute("disabled")).not.toBeNull();
  expect(button.textContent).toBe("…");
});
