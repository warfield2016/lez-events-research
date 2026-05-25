# 18 · Submission Checklist

A comprehensive, status-marked checklist of everything needed before this project is submission-ready. Because LP-0012 is closed, the same checklist applies to whichever target you eventually pick:

- **(A)** Community RFC PR to upstream LEZ for design discussion (lowest bar)
- **(B)** Standalone v0.1.0 release as a public artifact (credibility play)
- **(C)** LP-0011 Rust SDK prize when it transitions Draft → Open
- **(D)** Hypothetical reopened LP-0012 v2 (per the spec's "subsequent λPrizes" clause)

Each item is marked `[ ]` (todo), `[~]` (partial), or `[x]` (done) reflecting state as of the last commit on this branch. Items are also tagged with destination filters: every destination needs the **Universal** items; each destination has a small extra surface.

Legend for destination tags after each item:
- 🌐 = Universal (everyone needs it)
- 🤝 = (A) community RFC
- 🚀 = (B) standalone release
- 📦 = (C) LP-0011 Rust SDK
- 🏆 = (D) hypothetical LP-0012 v2

---

## 0. Decide the destination first

Without choosing a destination, the checklist's "done" line is ambiguous. The destination dictates which optional items become required and how much polish each item needs.

- [ ] Decide destination: A / B / C / D (or "publish docs + code as RFC, defer prize submission") 🌐

---

## 1. Code completeness (the actual gap analysis)

The project today implements **the decoder side** of the event system. The emitter side, sequencer integration, and indexer are designed but not implemented. The current state is roughly **30% of LP-0012's full functional surface** and **100% of a sound design RFC**.

### 1.1 Decoder + spec (DONE)

- [x] Rust canonical decoder (`code/lez-events-core/src/lib.rs`) 🌐
- [x] 11 unit tests covering round-trip, sequence gap, payload size, sentinels, CID 🌐
- [x] Wire format spec ([`docs/05_WIRE_FORMAT_SPEC.md`](05_WIRE_FORMAT_SPEC.md)) 🌐
- [x] Cross-layer CID derivation function 🌐
- [x] JS port for browser-based demo with byte-level conformance to Rust 🌐

### 1.2 Emitter side (NOT DONE)

The "Event API for programs" success criterion from LP-0012 specifies `emit_event(MyEvent { ... })`. We have the byte format but no emitter.

- [ ] `nssa_events::emit_event!` macro for guest-side use 📦🏆
- [ ] `#[derive(Event)]` proc-macro crate 📦🏆
- [ ] Per-program byte counter for budget enforcement 📦🏆
- [ ] `install_panic_hook()` for panic-survival behavior 📦🏆
- [ ] `commit_success_trailer()` / `commit_no_state_changes()` helpers 📦🏆
- [ ] no_std-compatibility verified for the emitter under `wasm32-unknown-unknown` 📦🏆
- [ ] Encoder tested inside a RISC0 guest binary 📦🏆

**Effort:** ~2 days. The proc-macro crate is the heaviest single item (~half a day).

### 1.3 Demo program (NOT DONE)

A LEZ program that exercises the emitter, used to produce real journals for the demo + tests.

- [ ] `programs/events_demo/` crate with `Instruction { EmitThree, EmitTwoThenPanic, EmitUntilBudgetExceeded, EmitNothing }` 🏆
- [ ] Guest binary in `program_methods/guest/src/bin/events_demo.rs` 🏆
- [ ] Demo program builds against a fork of LEZ at a pinned commit 🏆
- [ ] Demo events defined: `DemoCounter`, `DemoAlert` 🏆

**Effort:** ~half a day, contingent on having the emitter SDK first.

### 1.4 Sequencer integration (NOT DONE)

LP-0012 requires events to be retrievable via RPC, and emitted-on-failure to survive. Both demand sequencer changes.

- [ ] Patch `nssa/src/program.rs::execute` to return `ExecutionResult` instead of `Result<ProgramOutput, _>` 🏆
- [ ] Add `ExecutionOutcome` enum + outcome detection from journal 🏆
- [ ] Patch `sequencer/core/src/lib.rs::build_block_from_mempool` to record events on both success and failure paths 🏆
- [ ] Add `cf_tx_events` RocksDB column family (or extend `cf_rejected_tx` from PR #442) 🏆
- [ ] Add `lez_getTransactionEvents` RPC method 🏆
- [ ] Add `lez_getTransactionEventsBatch` (optional, for indexer efficiency) 🏆

**Effort:** ~2 days. Most of the surface is in [`docs/07_RUNTIME_INTEGRATION.md`](07_RUNTIME_INTEGRATION.md).

### 1.5 Reference indexer (NOT DONE)

- [ ] `tools/events_indexer/` Rust binary 🏆📦
- [ ] SQLite schema per [`docs/08_REFERENCE_INDEXER.md`](08_REFERENCE_INDEXER.md) 🏆📦
- [ ] Polling loop against sequencer RPC 🏆📦
- [ ] HTTP query interface (axum, 4 endpoints) 🏆📦
- [ ] Type registry builder for known event types 🏆📦

**Effort:** ~1 day.

### 1.6 CLI tool (NOT DONE — partially obviated by the static site)

- [ ] `tools/events_cli/` with `decode`, `invoke`, `deploy`, `receipt`, `tail` subcommands 🏆📦
- [ ] Connects to sequencer via standard jsonrpsee client 🏆
- [ ] Renders text + JSON 🏆

**Effort:** ~half a day. The site/decoder.js logic ports trivially.

### 1.7 Cycle benchmarks (NOT DONE)

- [ ] Add bench targets to `tools/cycle_bench/` 🏆📦
- [ ] Run benchmarks, commit `results/events.csv` 🏆📦
- [ ] Generate cost table for crate README 🏆📦

**Effort:** ~half a day, contingent on emitter SDK existing.

---

## 2. Documentation polish

### 2.1 Repo-level docs

- [x] Top-level `README.md` with badges, demo link, what's in the box 🌐
- [x] `LICENSE` (MIT) 🌐
- [~] `CONTRIBUTING.md` — currently absent; needed for community RFC 🤝
- [~] `CHANGELOG.md` — currently absent; standard for releases 🚀
- [~] `CODE_OF_CONDUCT.md` — community norms; optional but expected for serious open source 🤝
- [~] `SECURITY.md` — vulnerability disclosure policy; lightweight version is fine 🚀
- [ ] Crate-level `README.md` in `code/lez-events-core/` 🌐
- [ ] Site `README.md` in `site/` explaining the demo's purpose 🌐

**Effort:** ~1 hour for the small files.

### 2.2 In-package docs (already strong)

- [x] 18 design docs in `docs/` covering architecture, wire format, failure semantics, etc. 🌐
- [x] `docs/16_ECOSYSTEM_FIT.md` (cross-layer architecture) 🌐
- [x] `docs/17_DEPLOYMENT_PLAN.md` (GitHub + Vercel) 🌐
- [x] `docs/18_SUBMISSION_CHECKLIST.md` (this file) 🌐
- [ ] Update `docs/00_EXECUTIVE_SUMMARY.md` post-implementation to reflect actual code state 🌐
- [ ] Update `docs/14_SPRINT_PLAN.md` to mark completed days 🌐

### 2.3 Rustdoc

- [~] Public API has rustdoc — `lez-events-core/src/lib.rs` has good doc comments 🌐
- [ ] `cargo doc --no-deps` produces clean output with no warnings 🌐
- [ ] Doctests for `event_cid()` and `encode_stream()` 🌐
- [ ] Crate-level docs include a quickstart example 🌐

**Effort:** ~1 hour.

---

## 3. Tests + CI

### 3.1 Rust tests

- [x] 11 unit tests passing in lez-events-core 🌐
- [x] Test vectors generated from canonical implementation 🌐
- [ ] Proptest round-trip tests (broader than fixed vectors) 🌐
- [ ] Doctests run in CI 🌐
- [ ] Coverage report > 90% line coverage 🚀📦🏆
- [ ] Mutation tests (optional but credibility-building) 🚀

**Effort:** ~half a day for proptest + coverage.

### 3.2 JS conformance

- [x] 6 JS conformance tests pass against Rust fixtures 🌐
- [ ] Browser-side conformance test displayed on `/` of the demo (already implemented, needs verification under deployed environment) 🌐
- [ ] Additional vectors for edge cases (empty failure, max payload, malformed inputs) 🌐

### 3.3 CI workflows

- [x] `.github/workflows/ci.yml` — Rust tests + JS conformance + fixture-drift check 🌐
- [x] `.github/workflows/pages.yml` — auto-deploy demo to GitHub Pages 🌐
- [ ] CI badge in README links to a passing run (currently zero runs — need to push) 🌐
- [ ] Branch protection on `main` requiring CI green 🚀
- [ ] Dependabot for cargo + npm 🚀

**Effort:** ~30 minutes after first CI run lands.

### 3.4 Reproducibility

- [ ] `just demo` recipe works end-to-end from a clean clone 🏆
- [ ] `cargo build --release` works on Ubuntu 22.04 + macOS 14 🌐
- [ ] Demo verified by a third party from a fresh checkout 🤝🚀🏆

**Effort:** ~2 hours including the test on a fresh VM.

---

## 4. Demo + video

### 4.1 Demo site

- [x] Static HTML/JS decoder live in browser 🌐
- [x] Example fixtures loadable with one click 🌐
- [x] Spec conformance shown on the page 🌐
- [ ] Live URL verified working (need first GH Pages deploy to complete) 🌐
- [ ] Mobile-responsive rendering verified 🌐
- [ ] Lighthouse score > 90 (accessibility, performance) 🚀

**Effort:** GH Pages deploy is automated on first push (~5 min); other items are zero-effort.

### 4.2 End-to-end demo (for hypothetical LP-0012 v2)

- [ ] `just demo-events` recipe spins up sequencer, deploys program, runs invocations, queries events 🏆
- [ ] Demo output is deterministic enough that a reviewer's run matches the expected output 🏆
- [ ] Demo runs with `RISC0_DEV_MODE=0` (real proof generation) 🏆
- [ ] Tooling preflight checks (Rust version, RISC0, sqlite3) 🏆

**Effort:** ~half a day after the sequencer integration is done.

### 4.3 Narrated video

- [ ] 12-minute walkthrough script (have outline in [`docs/12_VIDEO_OUTLINE.md`](12_VIDEO_OUTLINE.md)) 🏆📦
- [ ] Recording with clean audio (real mic, not phone) 🏆📦
- [ ] Light editing (cut silences, trim build pauses) 🏆📦
- [ ] Terminal output showing `RISC0_DEV_MODE=0` and real proof gen 🏆
- [ ] Uploaded to YouTube unlisted, link in submission 🏆📦

**Effort:** ~3 hours total (record + edit + upload).

---

## 5. Legal + housekeeping

- [x] MIT license header in `LICENSE` 🌐
- [x] Copyright attribution to the author 🌐
- [ ] License header in each Rust source file (optional but standard) 🚀
- [ ] `Cargo.toml` includes `license = "MIT"`, `repository`, `keywords`, `categories` 🚀📦
- [x] Lambda Prize Terms & Conditions reviewed (see [`logos-co/lambda-prize/TERMS.md`](https://github.com/logos-co/lambda-prize/blob/main/TERMS.md)) 🏆📦
- [ ] Lambda Prize claim issue template ready: full legal name, country, Ethereum address 🏆📦

---

## 6. Discoverability + community

- [ ] Repo description + topics on GitHub (currently has description, no topics) 🌐
- [ ] Pinned to GitHub profile 🚀
- [ ] Posted to relevant community channel (Logos Discord `#builder-hub`) 🤝
- [ ] Published as a crate on crates.io (`cargo publish -p lez-events-core`) 🚀📦
- [ ] X/Twitter post linking to the repo + demo 🚀
- [ ] LP-prize submission PR opened (if D) 🏆

**Effort:** ~1 hour total.

---

## 7. Submission-specific items per destination

### 7A. Community RFC PR upstream 🤝

- [ ] Fork [logos-blockchain/logos-execution-zone](https://github.com/logos-blockchain/logos-execution-zone)
- [ ] Open a draft PR titled `RFC: Cross-layer event system (post-LP-0012 design exploration)`
- [ ] PR body links to this repo's `docs/00_EXECUTIVE_SUMMARY.md` and `docs/16_ECOSYSTEM_FIT.md`
- [ ] No code changes in the PR — just a markdown file in `docs/proposals/`
- [ ] Tag fryorcraken for visibility (optional)

**What's actually needed beyond Universal:** just opening the PR. No code completion required.

### 7B. Standalone v0.1.0 release 🚀

- [ ] Tag `v0.1.0` with release notes summarizing what ships
- [ ] Publish `lez-events-core` to crates.io
- [ ] Verify the GitHub Pages demo URL is alive
- [ ] Post the release to relevant community channels
- [ ] Optional: announce as a blog post / X thread

**What's actually needed beyond Universal:** the items in section 2.1 (CHANGELOG, etc.) and section 6.

### 7C. LP-0011 Rust SDK (when it opens) 📦

LP-0011 is currently **Draft**. We don't know the exact success criteria yet; this section is informed extrapolation.

- [ ] Wait for the prize to transition Draft → Open
- [ ] Re-read the LP-0011 spec when published; this checklist may need additions
- [ ] Complete sections 1.2 (emitter), 1.6 (CLI), 1.7 (cycle bench)
- [ ] Tutorial: "how to add events to your LEZ program" in a quickstart doc
- [ ] Demo program that uses the SDK (smaller than 7D's end-to-end)
- [ ] Video focused on the SDK developer experience (3-5 min)
- [ ] Submit as `Solution: LP-0011 — Rust SDK for LEZ structured events` PR to [logos-co/lambda-prize](https://github.com/logos-co/lambda-prize)

**Estimated additional work over current state:** ~3-4 days.

### 7D. Hypothetical LP-0012 v2 🏆

If LEZ ships a testnet version that breaks bristinWild's design and a v2 prize opens:

- [ ] Complete EVERY section above (1.2 through 1.7)
- [ ] Full sprint per [`docs/14_SPRINT_PLAN.md`](14_SPRINT_PLAN.md)
- [ ] Coordinate with PR #442 (receipts) if still open
- [ ] Submit as `Solution: LP-0012-v2 — ...` PR to logos-co/lambda-prize

**Estimated additional work over current state:** ~8-10 days.

---

## 8. The "smallest valid submission" path

If you want to ship the smallest defensible artifact today, do this in order:

1. **Commit the work-in-progress code** (the unstaged `code/`, `site/`, `.github/`) — _15 min_
2. **Push to main** so CI runs and GitHub Pages deploys — _2 min_
3. **Verify the demo URL works** — _3 min_
4. **Enable GitHub Pages via repo settings** if not auto-enabled — _2 min_
5. **Write CHANGELOG.md** with a brief v0.1.0 entry — _10 min_
6. **Tag v0.1.0** and create a GitHub Release — _5 min_
7. **(Optional) Open a draft RFC PR upstream** linking back to this repo — _30 min_

Total: **~1 hour** to ship a credible v0.1.0 release.

This is destination **(A) + (B)** done. It's NOT an LP-0012 v2 submission and NOT an LP-0011 submission — those need the additional code work in sections 1.2–1.7.

---

## 9. Honest summary

| What you have today | What you DON'T have today |
|---|---|
| 18 design docs | The actual `emit_event!` macro programs use |
| Working Rust decoder + 11 tests | Sequencer integration (RPC + storage) |
| Working JS decoder + 6 conformance tests | Demo program emitting real events |
| Static demo site (live on GH Pages after first push) | End-to-end demo against a real LEZ sequencer |
| Two CI workflows | Cycle bench numbers |
| MIT-licensed clean code | Narrated video |

This is a **respectable v0.1.0** as a design RFC + reference decoder. It is **not yet** a complete LP-0012-style submission, which requires the emitter side and sequencer integration (~5-8 more days of work).

**Recommendation:** ship today as destination (A) + (B). When LP-0011 transitions to Open, return to section 7C and complete the emitter + SDK pieces. Avoid (D) entirely unless LP-0012 v2 is actually announced.
