/** Shared fetch helpers: Response.json() is any, so every HTTP entry goes
 * through a runtime type guard (TS profile II.2). */

export function isMeResponse(value: unknown): value is { subject: string } {
  return (
    typeof value === "object" &&
    value !== null &&
    typeof (value as { subject?: unknown }).subject === "string"
  );
}

export function isLogoutResponse(value: unknown): value is { end_session_url?: string } {
  if (typeof value !== "object" || value === null) return false;
  const url = (value as { end_session_url?: unknown }).end_session_url;
  return url === undefined || typeof url === "string";
}

export type VerdictDto = { pull_request: number; verdict: string; reason?: string | null };
export type VerdictPage = { items: VerdictDto[]; total: number; offset: number; limit: number };

export function isVerdictPage(value: unknown): value is VerdictPage {
  if (typeof value !== "object" || value === null) return false;
  const page = value as { items?: unknown; total?: unknown };
  return (
    Array.isArray(page.items) &&
    typeof page.total === "number" &&
    page.items.every(
      (item) =>
        typeof item === "object" &&
        item !== null &&
        typeof (item as { pull_request?: unknown }).pull_request === "number" &&
        typeof (item as { verdict?: unknown }).verdict === "string",
    )
  );
}

/** Parse a JSON response through a type guard; null when the shape is wrong. */
export async function guardedJson<T>(response: Response, guard: (value: unknown) => value is T): Promise<T | null> {
  const value: unknown = await response.json();
  return guard(value) ? value : null;
}
