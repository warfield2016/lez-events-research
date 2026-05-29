# 19 · Pre-Submission Runbook

A sequential, dependency-aware runbook for turning the **v0.1.0 design RFC** (current state, shipped 2026-05-25) into a complete LP-style submission. Companion to [`docs/18_SUBMISSION_CHECKLIST.md`](18_SUBMISSION_CHECKLIST.md), which has the comprehensive gap analysis and rationale. This doc is **what to do next**, not why.

## Reading guide

- `[ ]` = todo · `[~]` = in-progress · `[x]` = done (since v0.1.0)
- **(BLOCKER)** = downstream items depend on this; do first
- Effort estimates assume one focused dev, no context-switching
- Each section ends with a **gate**: a measurable outcome you can verify before moving on

---

## State as of 2026-05-25 (post v0.1.0)

| Layer | Done | Active gap |
|---|---|---|
| Wire format spec | ✅ canonical | — |
| Rust decoder | ✅ 11 tests | — |
| JS decoder + browser demo | ✅ 6 conformance tests, live URL | — |
| CI + Pages auto-deploy | ✅ green | — |
| Docs (18 design files) | ✅ shipped | — |
| **Rust encoder for guest programs** | ❌ | **THIS IS THE CRITICAL GAP** |
| Sequencer integration | ❌ | for any LP-0012-class submission |
| Demo LEZ program | ❌ | needed for end-to-end demo |
| Reference indexer | ❌ | submission requirement |
| CLI tool | ❌ | submission requirement |
| Cycle benchmarks | ❌ | performance criterion |
| Narrated video | ❌ | hard λPrize requirement |
| Crates.io publish | ❌ | discoverability |

---

## Choose your destination FIRST

The runbook branches at the destination. Pick one before starting:

- [ ] **Destination A** — Community RFC PR upstream → jump to §6A (30 min)
- [ ] **Destination B** — Standalone v0.1.0 polish → jump to §6B (done; minor polish only)
- [ ] **Destination C** — [LP-0011 Rust SDK](https://github.com/logos-co/lambda-prize/blob/main/prizes/LP-0011.md) when it opens → run §1, §2, §3, §4 (SDK-only flow), §6C
- [ ] **Destination D** — Hypothetical LP-0012 v2 → run §1, §2, §3, §4, §5, §6D (full sprint)

Most-likely target: **C** when LP-0011 transitions Draft → Open. Sections below assume this is the active target unless otherwise marked.

---

## §1 — Emitter SDK (BLOCKER for C and D)

The Rust SDK that LEZ programs use to emit events. The single largest gap; everything downstream needs it.

### 1.1 Crate setup
- [ ] Add `code/lez-events-sdk/` workspace member with `Cargo.toml` depending on `lez-events-core`
- [ ] Configure for `no_std` + `wasm32-unknown-unknown` target (RISC0 guest target)
- [ ] Add `risc0-zkvm = { version = "1.x", default-features = false }` for guest-side env access

### 1.2 Event trait + derive macro
- [ ] Add `code/lez-events-sdk-derive/` proc-macro crate
- [ ] Implement `#[derive(Event)]` that generates:
  - `const DISCRIMINANT: u32` (program-defined, user supplies via `#[event(discriminant = 1)]` attribute)
  - `const QUALIFIED_NAME: &'static str`
  - `impl Event for T` with default borsh payload encoder
- [ ] Re-export `Event` derive from `lez-events-sdk`

### 1.3 emit_event! macro
- [ ] Implement `emit_event!($e:expr)` macro that:
  - Increments per-program sequence counter (thread-local `Cell<u32>`)
  - Constructs `EventRecord { discriminant, sequence, payload: borsh(e) }`
  - Calls internal buffer append
- [ ] Implement byte-budget check: refuse to emit if cumulative bytes > 64 KiB

### 1.4 Panic-survival path
- [ ] Implement `install_panic_hook()` that flushes buffer with `FAILURE_SENTINEL` + panic message before `env::halt(1)`
- [ ] Implement `commit_success_trailer()` for the normal-completion path
- [ ] Document the user-facing pattern in crate README: install hook in `fn main()` before any business logic

### 1.5 Tests
- [ ] Round-trip: encode in guest-emulator, decode with `lez-events-core`, compare
- [ ] Sequence numbers are dense (0, 1, 2…) across multiple emit calls
- [ ] Budget enforcement: 64 KiB + 1 byte payload rejected deterministically
- [ ] Panic survival: emit + panic produces a FAILURE-sentinel stream with prefix events recoverable

**Effort: ~2 days** · **Gate:** `cargo test -p lez-events-sdk` green; example program in `examples/` emits then panics, decoder retrieves events.

---

## §2 — Demo LEZ program (BLOCKER for D, optional for C)

A real LEZ program that exercises the SDK. Drives the demo + end-to-end tests.

### 2.1 Program crate
- [ ] Fork `logos-blockchain/logos-execution-zone` at the latest stable tag
- [ ] Add `programs/events_demo/` with `Instruction { EmitThree, EmitTwoThenPanic, EmitUntilBudget, EmitNothing }`
- [ ] Add corresponding guest binary `program_methods/guest/src/bin/events_demo.rs`
- [ ] Define two event types: `DemoCounter { index: u32, label: String }` and `DemoAlert { severity: u8, reason: String }`

### 2.2 Verify in-VM behavior
- [ ] Build guest binary against the LEZ workspace toolchain
- [ ] Run `RISC0_DEV_MODE=1 cargo test` — confirms the program executes and produces journals
- [ ] Manually decode produced journals with `lez-events-core::decode_journal` — confirms wire-format compatibility

**Effort: ~0.5 day** (contingent on §1 complete) · **Gate:** demo program runs in `integration_tests/` and produces decodable streams in all four instruction branches.

---

## §3 — Sequencer integration (BLOCKER for D only)

Required only if targeting LP-0012 v2. For LP-0011 SDK-prize this section is **skippable** — the SDK delivers value standalone.

### 3.1 Patch `nssa::Program::execute`
- [ ] Change return from `Result<ProgramOutput, NssaError>` to `Result<ExecutionResult, NssaError>`
- [ ] Add `ExecutionResult { output: Option<ProgramOutput>, events: Vec<EventRecord>, outcome: ExecutionOutcome }`
- [ ] Decode journal regardless of success/failure exit code

### 3.2 Sequencer block production
- [ ] Patch `sequencer/core/src/lib.rs::build_block_from_mempool` to record events on both branches
- [ ] Persist events even when transaction rejected (per LP-0012 reliability criterion)

### 3.3 Storage
- [ ] Add `cf_tx_events` RocksDB column family in `storage/src/sequencer/mod.rs`
- [ ] Implement `put_tx_events` / `get_tx_events` methods

### 3.4 RPC
- [ ] Add `lez_getTransactionEvents(tx_hash)` to `sequencer/service/rpc/src/lib.rs` trait
- [ ] Implement in `sequencer/service/src/service.rs`
- [ ] Add `lez_getTransactionEventsBatch(Vec<tx_hash>)` for indexer efficiency

**Effort: ~2 days** · **Gate:** integration test sends a transaction, queries `getTransactionEvents`, gets correct events back; runs against a standalone sequencer.

---

## §4 — CLI + indexer (BLOCKER for C and D)

### 4.1 CLI tool (`tools/events_cli/`)
- [ ] Implement `decode --hash <tx>` (queries RPC, decodes via `lez-events-core`)
- [ ] Implement `decode --hex <bytes>` (offline mode, mirrors browser demo)
- [ ] Output as text (default) and `--format=json`
- [ ] Single binary, distributed via `cargo install lez-events-cli`

### 4.2 Reference indexer (`tools/events_indexer/`)
- [ ] axum HTTP server, SQLite backend (per `docs/08_REFERENCE_INDEXER.md`)
- [ ] Polling loop: poll sequencer every 2s, ingest new blocks' events
- [ ] HTTP endpoints: `/events?type=X`, `/events?tx_hash=Y`, `/events?program=Z&since_block=N`, `/stats`
- [ ] Dockerfile + Fly.io / Railway deploy config

**Effort: ~1.5 days total** · **Gate:** `events_cli decode --hash 0x...` returns events from running indexer; `curl /stats` returns counts.

---

## §5 — Cycle benchmarks (D only, optional for C)

LP-0012's performance criterion: "Document the compute unit (CU) cost of emitting an event."

- [ ] Add `tools/cycle_bench/` target for `emit_event` (small payload, medium, large)
- [ ] Run benchmarks with `RISC0_DEV_MODE=1` (fast) + once with `=0` for proof-time
- [ ] Commit `results/events.csv` with raw numbers
- [ ] Generate cost table for `code/lez-events-core/README.md`

**Effort: ~0.5 day** (contingent on §1 complete) · **Gate:** numbers committed; README table renders; CI runs benchmarks on every push.

---

## §6 — Per-destination submission packaging

### §6A — Community RFC PR upstream 🤝
- [ ] Fork `logos-blockchain/logos-execution-zone`
- [ ] Open draft PR titled `RFC: Cross-layer event system (post-LP-0012 design exploration)`
- [ ] Body: link to repo + `docs/00_EXECUTIVE_SUMMARY.md` + `docs/16_ECOSYSTEM_FIT.md`
- [ ] Add `docs/proposals/cross-layer-events.md` (one file, copied from our `16_ECOSYSTEM_FIT.md`)
- [ ] Tag `@fryorcraken` for visibility (optional)
- [ ] Post to Logos Discord `#builder-hub` with PR link

**Effort: ~30 min** · **No code completion required for this destination.**

### §6B — Standalone v0.1.0 polish 🚀
Already shipped 2026-05-25. Outstanding polish only:

- [x] CHANGELOG.md committed
- [x] v0.1.0 tag + GitHub Release
- [x] CI green, Pages live
- [ ] Publish `lez-events-core` to crates.io: `cargo login && cargo publish -p lez-events-core`
- [ ] Add GitHub topics: `logos`, `lez`, `risc0`, `zkvm`, `events`, `rust`
- [ ] Pin repo to GitHub profile
- [ ] Post release to Logos Discord `#builder-hub`

**Effort: ~1 hour.**

### §6C — LP-0011 Rust SDK submission 📦
**Prerequisite:** prize must transition Draft → Open; re-read spec at that point.

- [ ] §1 complete (emitter SDK)
- [ ] §4 complete (CLI + indexer — likely)
- [ ] §5 optional (depends on LP-0011 wording about performance docs)
- [ ] Solution PR to `logos-co/lambda-prize`:
  - Title: `Solution: LP-0011 — Rust SDK for LEZ structured events`
  - Body: links to this repo + crates.io listing + demo video + cycle bench results
- [ ] Quickstart docs: "How to add events to your LEZ program in 5 minutes"
- [ ] Narrated 8-10 minute video focused on **SDK developer experience** (not the full end-to-end)
- [ ] File `lambda-prize-claim.yml` issue with full legal name, country, ETH address

**Effort: ~3-4 days additional** beyond current state.

### §6D — Hypothetical LP-0012 v2 submission 🏆
**Prerequisite:** prize must actually be announced. Don't speculatively build for D.

- [ ] §1 + §2 + §3 + §4 + §5 ALL complete
- [ ] `just demo-events` recipe per `docs/11_DEMO_SCRIPT.md`
- [ ] Recording showing terminal output with `RISC0_DEV_MODE=0` visible
- [ ] 12-minute narrated video per `docs/12_VIDEO_OUTLINE.md`
- [ ] End-to-end integration test in upstream's CI matrix
- [ ] Solution PR to `logos-co/lambda-prize`:
  - Title: `Solution: LP-0012-v2 — Structured event system for LEZ`
  - Coordinate with PR #442 (receipts) author if still active

**Effort: ~8-10 days additional** beyond current state.

---

## §7 — Pre-submission sanity checks (RUN BEFORE OPENING THE PR)

Regardless of destination, run these the day before submitting.

### 7.1 Repo hygiene
- [ ] No untracked files left in working tree
- [ ] No secrets, no `.env`, no API tokens anywhere in repo (`git grep -i 'secret\|password\|token' -- ':!docs'`)
- [ ] `.gitignore` complete; `target/`, `node_modules/`, `.DS_Store` all excluded

### 7.2 CI sanity
- [ ] All workflows green on the submission branch
- [ ] CI badges in README point to a green run
- [ ] No `#[ignore]` or `#[should_panic]` tests hiding failures

### 7.3 Build sanity (cold clone)
- [ ] `git clone <fork-url> /tmp/lez-events-test && cd /tmp/lez-events-test && cargo test --release` passes from scratch
- [ ] Tested on Ubuntu 22.04 (RISC0 official) **and** macOS 14
- [ ] First-time-user can follow README → working state in < 30 min

### 7.4 Demo sanity (live URL + script)
- [ ] Live URL responds with HTTP 200: `curl -I https://warfield2016.github.io/lez-events-research/`
- [ ] Conformance tests visible on page show all-green
- [ ] All six example fixtures load and decode correctly when clicked
- [ ] (For D only) `just demo-events` runs end-to-end on a clean VM with `RISC0_DEV_MODE=0`

### 7.5 Video sanity (C and D only)
- [ ] Audio is clean (real mic, not phone, no background music)
- [ ] Terminal text is readable (16pt monospace minimum)
- [ ] `RISC0_DEV_MODE=0` is visibly set in a shell line
- [ ] Real proof generation visible in the sequencer log
- [ ] No hidden errors silenced; failures shown and recovered
- [ ] Total runtime in 8-12 minute range; aim for 10

### 7.6 Documentation cross-check
- [ ] Wire format spec matches actual encoder output byte-for-byte (CI's fixture-drift check confirms this)
- [ ] Crate-level rustdoc has a working quickstart example
- [ ] CHANGELOG.md updated with the new version's entry
- [ ] README's "what's in the box" reflects what's actually shipped

### 7.7 Legal + claim form
- [ ] License is MIT or Apache-2.0 (per λPrize terms)
- [ ] Author of every commit is the submitter (no accidental other-author commits)
- [ ] `lambda-prize-claim.yml` template filled with legal name, country, Ethereum address
- [ ] Terms & Conditions reviewed: [logos-co/lambda-prize/TERMS.md](https://github.com/logos-co/lambda-prize/blob/main/TERMS.md)

---

## §8 — Submission moment

Once §7 is fully green:

- [ ] Final commit: bump version in `Cargo.toml` + `CHANGELOG.md`
- [ ] Tag the version: `git tag -a vX.Y.Z -m "..." && git push --tags`
- [ ] Create GitHub Release with release notes from CHANGELOG
- [ ] Open submission PR with the title format from §6X
- [ ] PR body includes:
  - Link to live demo
  - Link to video (unlisted YouTube acceptable)
  - Link to canonical commit being evaluated
  - One-line summary of trade-offs vs alternatives
- [ ] File `lambda-prize-claim.yml` issue **separately** with payment info
- [ ] Post a heads-up in Logos Discord `#builder-hub` linking the PR

---

## §9 — Post-submission (the patient part)

- [ ] Watch for reviewer comments on the PR (median ~4-8 weeks per Lambda Prize FCFS dynamics)
- [ ] Don't submit a second PR for the same prize until reviewer says yes/no on the first (`max 1/week`, `max 3 total`)
- [ ] If feedback is pass: claim issue gets processed → USDT to ETH address within ~2 weeks of approval
- [ ] If feedback is fail: read the comment, decide if a v2 is worth it (often it's not; better to pivot to next prize)
- [ ] Either way: update memory with outcome for next bounty session

---

## Status of THIS runbook

This doc reflects the project state as of v0.1.0 (2026-05-25). If items in §1-§5 get completed, update them to `[x]` and amend §6/§7 references accordingly. The destination-selection step in §0 should be re-validated when LP-0011 transitions to Open.

**Next action right now:** decide §0's destination. Without that, this runbook is unactionable.
