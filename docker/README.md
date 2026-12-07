# Packaging and local deployment (M1-8)

## Local development, verified

```console
docker compose -f docker/compose.yml up --build
curl -fsS http://127.0.0.1:8095/healthz   # -> ok
curl -fsS http://127.0.0.1:8095/          # -> the branded shell (embedded front)
```

- `app` is built from `docker/Dockerfile` (context: the repository root):
  the `web/` front is built with node first, then the Rust binary is built
  with `crates/web/build.rs` embedding `web/dist` into the binary. The
  service binds loopback only; the compose file maps `127.0.0.1:8095:8080`.
- `db` is `postgres:17-alpine` on `127.0.0.1:5545`, database `lisage`,
  user `lisage`; `DATABASE_URL` points the app at it. The PostgreSQL store
  implementation lands at M1-9 behind the same contract.

## Deployment (truthful state)

- The image is published as `ghcr.io/saucisson-pn/lisage`; the continuous
  deployment of `daily` to `lisage.linard.fr` is M1-10.
- The service stays loopback-bound on the VPS (`127.0.0.1:8095`); the
  reverse proxy, TLS certificate and DNS stay with the human
  (saucisson-pn/infrastructure tracks the nginx 443 block and the AAAA
  record for `lisage.linard.fr`).
- The deployment uses the shared `repo-postgres-1` container on the VPS
  with a dedicated `lisage` database (M1-9); local dev uses the compose
  `db` service above.
