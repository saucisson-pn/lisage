# ADR-0108: Authentication (OIDC server, Authorization Code + PKCE, server-side sessions)

- Status: draft (date-opened: 2026-12-07; acceptance per ADR-0011 - seven-day
  draft window and a respected-in-code reviewer verdict required; the backing
  issue #30 carries `needs-human` to track acceptance)
- Date: 2026-12-07
- Drafted at: M3-1 (issue #30), number reserved by the rebuild plan v3
  numbering map.
- Reversal cost: the auth routes mount behind a flag that is off by default
  (no `AUTH_ISSUER` configured); disabling removes the `/auth/*` surface and
  the session cookie without touching any other route. The IdP clients are
  managed on the infrastructure side and are not created by this repository.

## Context

Lisage must authenticate users through the shared Zitadel IdP at
`https://auth.linard.fr` only - no local accounts, no shared secret
(directive `docs/lisage-web-v1/web-interface-directive.md`, section 2; the
lisage Web and API clients already exist on the IdP, per
`saucisson-pn/infrastructure` docs). The browser must never see an OIDC
token: the server drives the flow. Machine access (PAT) is validated by
introspection at M3-2 (issue #31).

## Options considered

1. Local accounts with passwords. Rejected: the directive forbids local
   authentication; the account comes from the IdP.
2. Front-driven SPA flow (tokens in the browser). Rejected: the browser
   would hold OIDC tokens; the directive requires a server-driven flow with
   an httpOnly session cookie.
3. Server-driven Authorization Code + PKCE S256, local RS256 validation
   against the JWKS, server-side sessions. Chosen.

## Decision

- IdP: Zitadel, issuer `https://auth.linard.fr`; the endpoints are read from
  `/.well-known/openid-configuration`, never hard-coded.
- Browser flow, driven by axum in `lisage-web`:
  - `GET /auth/login?returnTo=...`: `state` + `nonce` + PKCE S256, `returnTo`
    validated as an internal path (starts with `/`, not `//`), 302 to the
    authorize endpoint.
  - `GET /auth/callback`: `state`/`nonce` check, code exchange, local RS256
    validation of the id token (issuer, audience = web client id, nonce,
    expiry), session creation, 302 to `returnTo`.
  - `POST /auth/logout`: token revocation, session destruction, cookie
    destruction; the response carries the RP-initiated `end_session` URL.
- Session: `lisage-session` cookie, `HttpOnly`, `Secure`, `SameSite=Lax`,
  `Path=/`, rotated at every login (a fresh random id), bounded lifetime
  pinned at **12 hours** (`Max-Age=43200`). Server-side storage behind a
  `SessionStore` port in `lisage-web`; the in-process implementation ships at
  M3-1 (the directive explicitly allows process-memory sessions: no
  multi-user persistence in v1). Wiring the durable ADR-0101 store requires
  a composition root that can see both `lisage-web` and `lisage-backend`,
  which the M1-2 boundary forbids inside `lisage-web` itself; that wiring is
  a recorded follow-up, not a silent deviation.
- Machine access: Zitadel PAT (`Authorization: Bearer`) validated by
  introspection (M3-2), audience = the lisage API client id.
- Env vars (unified saucisson contract): `AUTH_ISSUER`, `AUTH_CLIENT_ID`,
  `AUTH_CLIENT_SECRET`, `AUTH_ALLOWED_AUDIENCES`, `AUTH_DISABLED`, plus
  `AUTH_REDIRECT_URI` (default `https://lisage.linard.fr/auth/callback`).
  Secrets live only in GitHub Actions secrets and the VPS env file, never in
  the repository.
- `AUTH_DISABLED=1` is a local-dev-only guard rail: honored only when
  `LISAGE_ENV` is `dev` or `test`; anywhere else it is a configuration error.
  A test fails if it is active outside dev.
- Feature flag (engineering-rules N1): the `/auth/*` routes mount only when
  `AUTH_ISSUER` is set and `AUTH_DISABLED` is not `1` - default off while this
  ADR is in draft.

## Consequences

- Local development, CI and tests run with zero auth infrastructure (no
  `AUTH_ISSUER` → routes absent, public surface only).
- Enabling auth in production is a human action (env + flag), minutes; the
  ADR then goes through the ADR-0011 acceptance window.
- Sessions are process-local in v1: a restart logs users out, and the
  durable store wiring is queued behind the composition-root decision.

## HTTP surface contract (`/auth/*`, mounted only when the flag is on)

| Route | Method | Success | Errors |
|---|---|---|---|
| `/auth/login?returnTo=<internal path>` | GET | `302` to the authorize endpoint (state, nonce, PKCE S256 challenge) | `400` bad `returnTo` |
| `/auth/callback?code=...&state=...` | GET | `302` to `returnTo` + `Set-Cookie: lisage-session=...` (HttpOnly, Secure, SameSite=Lax, Path=/, Max-Age=43200) | `400` unknown/expired state, `502` token exchange or id-token validation failure |
| `/auth/logout` | POST | `200` JSON `{ "end_session_url": string|null }` + clearing `Set-Cookie` | `502` revocation failure |

Every error on this surface is one typed payload, RFC 9457
`application/problem+json`:

```json
{ "title": "Bad Request", "status": 400, "reason": "bad_request", "detail": "..." }
```

`reason` is a stable machine-readable string: `bad_request` (400),
`session_required` (401), `idp_error` (502), `config_error` /
`auth_disabled_outside_dev` (500).
