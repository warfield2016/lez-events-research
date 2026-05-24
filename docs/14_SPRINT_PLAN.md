# 14 · Sprint Plan

10 working days for a solo dev. Day-by-day breakdown with explicit gates, deliverables, and decision points.

## Calendar assumptions

- Start: as soon as possible — see [13_RISK_ANALYSIS R1](13_RISK_ANALYSIS.md)
- 6-8 productive hours per day
- Buffer day at the end for video + polish
- Submission target: end of day 10

## Day-by-day

### Day 0 — Pre-flight (today)

- [x] Read the prize spec carefully
- [x] Clone LEZ repo, read README + tutorials
- [x] Map the program model (NSSA, RISC0 journal)
- [x] Read related issues #379 #442 #443
- [x] Produce this research package

Output: this directory.

### Day 1 — De-risk the panic-hook design (CRITICAL)

**Half day.** Build the minimal prototype that proves the architecture works.

Tasks:

- Fork the repo, branch `events-lp-0012`
- Create `nssa_events/` crate with bare-minimum panic hook + one `env::commit_slice` call
- Write a one-instruction test program that emits one byte, then panics
- Confirm: `session_info.journal.bytes` on the host contains the byte after panic
- If success → proceed to Day 2
- If failure → switch to Approach A (host-side journal recovery), redesign rest of plan

Gate: **the prototype journal contains panic-emitted bytes.** Until this gate passes, no further work.

### Day 2 — Wire format implementation

Tasks:

- Implement `nssa_events::encoder` (guest-side): header commit, frame commit, trailer commit
- Implement `nssa_events::decoder` (host-side): parse header, walk frames, identify trailer
- Write `tests/wire_format_vectors.rs` with the spec test vectors from [05_WIRE_FORMAT_SPEC.md](05_WIRE_FORMAT_SPEC.md)
- Get all vectors passing

Gate: vector tests green; round-trip tests green.

### Day 3 — SDK ergonomics

Tasks:

- Implement `#[derive(Event)]` proc macro in `nssa_events/derive`
- Implement `emit_event!` macro
- Implement `install_panic_hook()`
- Implement `commit_success_trailer()` and `commit_no_state_changes()`
- Write `examples/quickstart.rs` showing typical usage

Gate: a hand-written guest program using only `emit_event!` and `install_panic_hook()` produces a valid stream.

### Day 4 — Demo program

Tasks:

- Create `programs/events_demo/` (host crate) + `program_methods/guest/src/bin/events_demo.rs` (guest)
- Implement `DemoInstruction { EmitThreeAndComplete, EmitTwoThenPanic, EmitUntilBudgetExceeded, EmitNothing }`
- Define demo event types: `DemoCounter { index: u32, message: String }` and `DemoAlert { severity: DemoSeverity, reason: String }`
- Compile against the SDK
- Integration test: deploy the program in the standalone sequencer, invoke each instruction, verify journal contents

Gate: `cargo test -p integration_tests --release -- events_demo` passes with `RISC0_DEV_MODE=1`.

### Day 5 — Host integration

Tasks:

- Modify `nssa/src/program.rs::execute` to return `ExecutionResult` (see [07_RUNTIME_INTEGRATION.md](07_RUNTIME_INTEGRATION.md))
- Update `sequencer/core/src/lib.rs::build_block_from_mempool` to capture events
- Add `cf_tx_events` column family to `storage/src/sequencer/mod.rs`
- Add `get_transaction_events` RPC method
- Update existing call sites that consumed `ProgramOutput` directly

Gate: existing integration tests (token, AMM, etc.) still pass; new test verifies events are persisted and retrievable.

### Day 6 — Reference indexer + CLI

Tasks:

- Implement `tools/events_indexer/` (polling loop, SQLite schema, HTTP query interface)
- Implement `tools/events_cli/` (decode, deploy, invoke, receipt commands)
- Wire CLI's `decode` command to the host decoder
- End-to-end: indexer pulls events from sequencer, queries return data

Gate: `curl http://localhost:9090/stats` returns expected data after the indexer backfills.

### Day 7 — Demo script + Justfile

Tasks:

- Write the `just demo-events` recipe per [11_DEMO_SCRIPT.md](11_DEMO_SCRIPT.md)
- Test it end-to-end with `RISC0_DEV_MODE=0`
- Iterate on output formatting until it's reviewer-ready
- Add tooling checks to fail fast on missing deps

Gate: a fresh checkout + `just demo-events` produces the expected output on a clean Ubuntu 22.04 VM.

### Day 8 — Cycle bench + docs polish

Tasks:

- Implement cycle_bench targets for events
- Run benches, commit `results/events.csv`
- Generate cost table for the README
- Write `docs/event-format.md` (extract from [05_WIRE_FORMAT_SPEC.md](05_WIRE_FORMAT_SPEC.md))
- Write `nssa_events/README.md` with the quickstart
- Write the top-level README section announcing the events feature

Gate: all documentation in place; cost table reflects real numbers.

### Day 9 — CI + polish + edge cases

Tasks:

- Add CI jobs per [09_TESTING_PLAN.md](09_TESTING_PLAN.md)
- Run on macOS to catch platform issues
- Fix any flakes / warnings / clippy lints
- Review every doc file with fresh eyes
- Address every prize success criterion line-by-line, confirm we hit it
- Cut a draft PR against `logos-blockchain/logos-execution-zone` to signal intent

Gate: CI green on the events branch; submission checklist complete.

### Day 10 — Video + submission

Tasks:

- Record the 12-minute walkthrough per [12_VIDEO_OUTLINE.md](12_VIDEO_OUTLINE.md)
- Light editing (cut dead air, trim build pauses)
- Upload to YouTube unlisted
- Final submission per prize requirements:
  - Public repo link
  - Video link
  - Demo script reproducibility statement
  - License (MIT) declared

Gate: submission posted; victory or feedback loop.

## Dependency graph

```
Day 1 ────────┐
              ↓
Day 2 ────→ Day 3 ────→ Day 4 ──┐
                                ↓
              Day 5 ──────────→ Day 6 ──→ Day 7 ──→ Day 8 ──→ Day 9 ──→ Day 10
                                              │
              Day 5 ────────────────────────→ Day 7
```

Day 5 can run in parallel with Day 6 if you have help. Solo: serial as drawn.

## Parking lot — punted if behind

Cut these in order if behind schedule:

1. **Reference indexer HTTP server.** Could ship just the polling + SQLite, no HTTP. The prize allows "minimal" indexer.
2. **Privacy circuit integration.** Document the design, skip the code. Reviewer note risk acceptable.
3. **macOS testing.** Ship Ubuntu-only; document.
4. **Cycle bench full table.** Ship just one benchmark + an estimate for the rest.
5. **Indexer batch RPC method.** Ship single-tx-per-call; document the future batch method.

Do NOT cut:

- The panic hook + journal-survival path (it IS the prize)
- The wire format spec doc (it's an explicit submission requirement)
- The `just demo-events` reproducible script (explicit requirement)
- The 12-minute video (explicit requirement)
- Tests for failure-path persistence (explicit requirement)

## Daily standup template

For each working day, before starting:

```
Yesterday: <one-line summary of what shipped>
Today: <the gate I'm trying to pass>
Blockers: <empty or one-line; if a blocker is real, address before coding>
```

Write this in a `LOG.md` in your branch. Three lines, end of day. Helpful for context if you take a break and resume.

## When to call it

The submission is ready when:

1. `just demo-events` runs cleanly on a fresh Ubuntu checkout (record the run)
2. Every success criterion in the prize spec has a corresponding test that passes
3. The wire format spec is complete and matches the implementation byte-for-byte
4. The video is recorded, edited, and uploaded
5. CI is green on the submission branch
6. The repo is public, MIT-licensed, with a README explaining the system in 5 minutes

If you find yourself adding features past day 9, **stop**. Submit what you have. Iteration is free; re-submission may be capped at 3 per the prize rules.

## Worst-case planning

If by end of Day 5 you don't have host integration working, the realistic options:

- **Cut the privacy circuit work** (already in parking lot)
- **Use embedded receipts** instead of a separate column family (less code)
- **Skip the simulate_tx interaction** entirely; treat #442/#443 as parallel work

If by end of Day 8 you don't have the demo script working, the realistic options:

- **Simplify the demo program** to just two instructions (success + panic)
- **Drop the indexer demo** from the script; mention it works separately

If by end of Day 10 the video isn't done, **record it anyway with imperfect production**. A 12-minute walkthrough with rough cuts beats no video.
