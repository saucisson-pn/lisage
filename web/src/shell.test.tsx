import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { App } from "./App";
import { Button } from "./components/Button";
import { AccountMenu, ErrorBoundary, Logo, NotFound } from "./components/Chrome";
import { ReviewPanel } from "./components/ReviewPanel";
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

function stubFetch(handler: (url: string, init?: RequestInit) => Promise<Response>) {
  vi.stubGlobal("fetch", vi.fn(handler));
}

test("a 401 from /api/me offers the login redirect with returnTo, never a raw error", async () => {
  stubFetch(async () => new Response("problem", { status: 401, headers: { "content-type": "application/problem+json" } }));
  window.history.replaceState({}, "", "/workshop?x=1");
  render(<AccountMenu />);
  const link = await screen.findByTestId("login-link");
  expect(link.getAttribute("href")).toBe(`/auth/login?returnTo=${encodeURIComponent("/workshop?x=1")}`);
  expect(screen.queryByRole("alert")).toBeNull();
  window.history.replaceState({}, "", "/");
  vi.unstubAllGlobals();
});

test("a 200 from /api/me shows the subject; logout posts and follows end_session_url", async () => {
  stubFetch(async (url) =>
    url === "/api/me"
      ? new Response(JSON.stringify({ subject: "user-42", credential: "session_cookie" }), { status: 200 })
      : new Response(JSON.stringify({ end_session_url: "https://idp.example/end_session" }), { status: 200 }),
  );
  const hrefSetter = vi.fn();
  Object.defineProperty(window, "location", {
    value: { href: "", reload: vi.fn(), pathname: "/", search: "" },
    writable: true,
  });
  Object.defineProperty(window.location, "href", { set: hrefSetter, get: () => "" });
  render(<AccountMenu />);
  expect((await screen.findByTestId("account-subject")).textContent).toBe("user-42");
  const logout = screen.getByRole("button", { name: "Log out" });
  fireEvent.click(logout);
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(fetch).toHaveBeenCalledWith("/auth/logout", expect.objectContaining({ method: "POST" }));
  expect(hrefSetter).toHaveBeenCalledWith("https://idp.example/end_session");
  vi.unstubAllGlobals();
});

test("a malformed /api/me body does not become a session", async () => {
  stubFetch(async () => new Response(JSON.stringify({ nope: 1 }), { status: 200 }));
  render(<AccountMenu />);
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(screen.queryByTestId("account-subject")).toBeNull();
  expect(screen.getByTestId("account-menu").textContent).toBe("Checking session…");
  vi.unstubAllGlobals();
});

test("the review panel asks for login on a 401", async () => {
  stubFetch(async () => new Response("problem", { status: 401 }));
  render(<ReviewPanel />);
  expect((await screen.findByTestId("review-panel")).textContent).toBe(
    "Log in to review the proposed daily tests.",
  );
  vi.unstubAllGlobals();
});

test("the review panel lists verdicts and refuses with a reason", async () => {
  stubFetch(async (url, init) => {
    if (url === "/api/verdicts" && (!init || init.method !== "POST")) {
      return new Response(
        JSON.stringify({ items: [{ pull_request: 63, verdict: "accepted", reason: null }], total: 1, offset: 0, limit: 50 }),
        { status: 200 },
      );
    }
    return new Response(JSON.stringify({ pull_request: 64, verdict: "refused", reason: "dup" }), { status: 201 });
  });
  render(<ReviewPanel />);
  expect(await screen.findByTestId("verdict-63")).toBeDefined();
  fireEvent.change(screen.getByTestId("review-pr-input"), { target: { value: "64" } });
  fireEvent.change(screen.getByTestId("review-reason-input"), { target: { value: "dup" } });
  fireEvent.click(screen.getByRole("button", { name: "Refuse" }));
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(fetch).toHaveBeenCalledWith(
    "/api/verdicts",
    expect.objectContaining({
      method: "POST",
      body: JSON.stringify({ pull_request: 64, verdict: "refused", reason: "dup" }),
    }),
  );
  vi.unstubAllGlobals();
});

test("a loading button is disabled and shows the busy label", () => {
  render(<Button loading>Run</Button>);
  const button = screen.getByRole("button", { name: "…" });
  expect(button.getAttribute("disabled")).not.toBeNull();
  expect(button.textContent).toBe("…");
});
