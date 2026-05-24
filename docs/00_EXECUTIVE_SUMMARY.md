# 00 · Executive Summary

## The prize in one sentence

Build the structured event-emission system for LEZ programs that survives transaction failure, has a clean Rust SDK + decoder, and exposes events via the sequencer RPC — first complete submission wins $1,200.

## The thesis: this prize is really a journal-framing problem

The success criteria look broad — Rust API, deterministic encoding, RPC retrieval, panic survival, indexer support, CU docs, demo, video. But **all of them collapse onto one technical decision**: how do you frame the RISC0 journal so that events committed before a panic remain parseable by the host?

Every other criterion is mechanical work that flows from getting the framing right. The wire format, the SDK ergonomics, the indexer, the receipts all sit downstream of one decision: **append-only length-prefixed events, with a final "success" sentinel committed at the end of normal execution**.

That single design choice answers:

- **Panic survival** — the framing is recoverable even if execution halts mid-stream
- **Determinism** — emission order on the wire equals call order in the program (no reordering possible)
- **Indexer-friendliness** — fixed header + length-prefix is trivial to scan
- **Privacy** — discriminant-tagged events let private-execution circuits include or exclude events per type
- **CU cost** — exactly one `env::commit_slice` call per event, predictable cost

A submission that frames the journal correctly and ships clean SDK + decoder + indexer + demo + video wins. A submission that takes the obvious naive approach (events as a `Vec<Event>` appended to `ProgramOutput`) fails the panic-survival criterion and loses.

## The unfair advantage

Three things tilt the table toward a builder who reads the repo carefully:

1. **Issue [#379](https://github.com/logos-blockchain/logos-execution-zone/issues/379) is the meta-roadmap.** The "TX error visibility + simulation + fork mode" proposal lays out the entire transaction-observability strategy. Our event work fits as a sibling to PR-B (receipts) being built in issue [#442](https://github.com/logos-blockchain/logos-execution-zone/issues/442). Reading both gives the precise vocabulary and design vocabulary the maintainers expect.

2. **The journal is already incremental in RISC0.** `env::commit_slice` writes to a growing byte buffer; `session_info.journal` is `Vec<u8>` accessible on the host even when execution did not produce a normal `ProgramOutput::write()`. We don't need protocol changes — we need a framing convention.

3. **`nssa_core::program::ProgramOutput::write()` calls `env::commit(&self)` once.** That's the only journal touch in every existing program. By introducing a tagged frame and committing events as prefix-frames before the trailing `ProgramOutput`, we preserve full backward compatibility: existing decoders that read `risc0_zkvm::serde::Deserializer` on `journal.bytes` still work if they advance past the event prefix first.

## What we are building (3-sentence version)

A guest-side `nssa_events` crate that exposes `emit_event!(MyEvent { … })` and installs a panic hook that flushes any buffered events to the journal before halting. A host-side `nssa_events::decoder` that scans the journal for the LEZ-Events frame and yields `DecodedEvent` records regardless of execution outcome. A sequencer patch that stores decoded events alongside the transaction receipt (PR-B integration) and exposes them via a new `get_transaction_events` RPC.

## What we are deliberately *not* building

- A new IDL or schema registry hosted off-chain — the prize explicitly says no "framework-wide magic"
- A full hosted explorer — out of scope; the reference indexer is intentionally minimal
- A modification to the privacy circuit beyond opting events into the journal commitment — the privacy circuit team is actively working there (issue [#469](https://github.com/logos-blockchain/logos-execution-zone/issues/469))

## Win conditions, restated

| Criterion | Our answer |
|---|---|
| Rust API for emitting events | `emit_event!(T)` macro + `#[derive(Event)]` proc-macro |
| Deterministic encoding | Length-prefixed frames with stable discriminants from `BLAKE3(type_name)` |
| Human rendering | `nssa-events decode <tx-hash>` CLI tool emitting JSON or table |
| RPC retrieval | New `get_transaction_events(hash)` method on sequencer RPC |
| Emit-on-failure | Panic hook flushes before halt; host parses journal even on `ExitCode::Halted(1)` |
| Size limit | Hard cap at 16 KiB per transaction; deterministic `EventBudgetExceeded` halt with marker frame |
| CU cost docs | `cycle_bench` integration in `tools/`, table in README per event type |
| Sequencer integration | Extends PR-B receipt system (#442); falls back to standalone if PR-B not yet merged |
| Tests | Borsh round-trip, ordering, panic-path, size-limit, end-to-end against standalone sequencer |
| CI green | Matrix on Ubuntu + macOS, `RISC0_DEV_MODE=1` for unit, `RISC0_DEV_MODE=0` for one demo job |
| Reproducible demo | `just demo-events` runs full end-to-end against local sequencer |
| Video | 12-minute walkthrough showing terminal with `RISC0_DEV_MODE=0` and live proof gen |

## Sprint sizing

10 working days for a solo dev. The plan in [14_SPRINT_PLAN.md](14_SPRINT_PLAN.md) breaks it down day-by-day. Critical-path bottleneck: getting the panic-hook + journal-framing right on day 1-2, because everything else depends on it.

## Honest win-probability assessment

See [15_WIN_PROBABILITY.md](15_WIN_PROBABILITY.md) for the full analysis. Headline: **~45% likelihood of winning** for a careful solo builder who starts within the next 3 days and follows this plan. The downside risks are (a) someone submitting before us, (b) maintainer pushback on our framing choice during evaluation, (c) RISC0 panic-journal interactions being subtler than docs suggest. All are mitigated in [13_RISK_ANALYSIS.md](13_RISK_ANALYSIS.md).
