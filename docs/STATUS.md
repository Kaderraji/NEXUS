# NEXUS — Status

Last updated: 2026-12-09

## Done

- **Phase 0** — environment audit, dependency audit, first benchmark, 7 reports
  in `nexus/research/phase-0/`. Verdict: CONDITIONAL.
- **Phase 0.5** — installed the 5 authorized dev packages (27 new, 0 upgraded,
  0 removed); built the native Rust GTK4 + WebKitGTK 6 harness; ran 27 controlled
  benchmark runs (Chrome / Brave / native, 1 / 3 / 5 apps, 3 reps); ran the
  unload experiment and the close-recovery test; wrote 12 reports in
  `nexus/research/phase-0.5/`. Gate D: **REDESIGN**.
- Repo initialised in git; `Makefile` with a real `make check`; `AGENTS.md`,
  `docs/MEMORY.md`, this file.

## In progress

Phase 1 has **not** started. Exact stopping point: Phase 0.5 is closed and
reviewed only by measurement; the next action awaits the user's explicit
authorization to begin Phase 1 (recommended scope is §4 of
`nexus/research/phase-0.5/ARCHITECTURE_DECISION.md`).

## Next steps

1. `MemoryPressureSettings` experiment on a `WebContext`-based harness variant —
   the only untested lever that could reopen the memory question.
2. User-supervised, authenticated compatibility pass for the six target sites
   (WhatsApp, Telegram, Gmail, Meet, YouTube, Discord); no compatibility claim
   exists until then.
3. Phase 1 slice 1: per-app engine adapter (`WebKitAdapter` / `ChromiumAdapter`)
   with the engine choice persisted per app.
4. Decide the product positioning in writing (lifecycle controller, not memory
   optimizer) before any UI work.

## Blockers

- **Authorization:** Phase 1 requires explicit user approval; none given.
- **Calls:** no active-call detection API; automatic lifecycle management stays
  conservative until a reliable signal exists.
- **DRM:** no Widevine in WebKitGTK, so DRM media needs the Chromium fallback.
- **Toolchain:** `rustfmt` / `clippy` absent; no Rust lint step is possible
  without installing packages.
- **Evidence base:** one machine, one session, unauthenticated pages only;
  cold/warm start, switching latency, 10-minute idle, codecs, notifications,
  media and clipboard remain unmeasured.
