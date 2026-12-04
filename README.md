# Lisage

Lisage is the attributed decision-diagram engine: a Rust core (pools,
handles, reduction chain, saturation, traces) with a read-only public API,
a workshop write API, and a Reader for step-by-step inspection of
executions. The behavioral reference is `saucisson/lisage`, branch
`daily`.

This repository is a rebuild from the gabarit template
(`saucisson-pn/gabarit`), run on the gabarit protocol: the constitution
lives in `AGENTS.md` and `docs/`; the agent drivers are consumed as the
pinned `saucisson-gabarit` package (ADR-0018), never vendored.

Status: seeded on 2026-12-04 per rebuild plan v3 (M1-1). The milestones
M1-M10 are instantiated as issues; the workspace skeleton lands with
M1-2.
