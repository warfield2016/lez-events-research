# 12 · Video Outline

The prize requires:

> A narrated video walkthrough in which the builder explains what they built and why, walks through the architecture and key implementation decisions, and demonstrates the full end-to-end flow. A silent screencast is not sufficient.
>
> The recording must show terminal output (including proof generation) to confirm `RISC0_DEV_MODE=0` was active.

Estimated runtime: **12 minutes**. Past these constraints, evaluators stop watching. Under 8 minutes risks looking thin. 10-12 is the sweet spot.

## Structure

```
[0:00 - 0:45]   Intro: who, what, why
[0:45 - 2:30]   The problem and the trade-off space
[2:30 - 4:30]   Architecture walkthrough
[4:30 - 5:30]   Wire format spec
[5:30 - 7:00]   Code walkthrough: SDK + sequencer integration
[7:00 - 10:30]  Live demo with RISC0_DEV_MODE=0
[10:30 - 11:30] Reference indexer + queries
[11:30 - 12:00] Wrap: trade-offs, future work, ask
```

## Script

### [0:00 - 0:45] Intro

> "Hi, I'm <name>. This is my submission for LP-0012 — the structured event system for LEZ programs. Today I'll show you:
>
> 1. What problem this solves
> 2. The architecture and the one critical design decision that drives everything
> 3. The Rust SDK and how programs emit events
> 4. The sequencer integration
> 5. A live end-to-end demo with real proof generation
>
> Total runtime is about 12 minutes."

Show: title slide with project name and prize ID.

### [0:45 - 2:30] The problem

> "Today, when a LEZ transaction fails, clients learn nothing about why. The `get_transaction` RPC returns null. Logs are dropped. State changes revert. Debugging is harder than it should be.
>
> Other ecosystems solved this differently. Solana exposes `meta.logMessages` per transaction — strings, but available even on failure. Ethereum has structured logs but they revert on failure. Cosmos has typed events as first-class RPC. Each made trade-offs.
>
> The prize asks for the LEZ-flavored version: typed events, machine-readable, panic-survivable.
>
> Here's the central technical problem: events and state changes flow through the same RISC0 journal. State changes must revert on failure. Events must not. How do you frame the journal to make this work?"

Show: a side-by-side comparison slide of Solana, ETH, Cosmos event models. Then a zoom into the LEZ journal byte layout.

### [2:30 - 4:30] Architecture

> "Here's the architecture in one diagram."

Show: the wire format diagram from `03_EVENT_SYSTEM_DESIGN.md`.

> "The journal is structured as: a 12-byte magic header, a sequence of length-prefixed event frames, a 3-byte trailer indicating outcome, and finally the existing `ProgramOutput` bytes.
>
> The critical insight: `env::commit_slice` in RISC0 is **incremental**. Each call appends bytes to the journal that survive even if the program panics later. By committing event frames eagerly and reserving the trailer for the very end of normal execution, we get panic-survival for free.
>
> When a program panics, our SDK's panic hook fires. The hook writes a `0xFF 0x01` trailer (panic) before halting. The host decoder sees the trailer and knows: events are present, state changes are not.
>
> Every other criterion — deterministic encoding, indexer-friendliness, RPC retrieval — falls out of this one framing choice."

Show: live drawing or pre-rendered diagram of byte layout. Highlight the trailer byte.

### [4:30 - 5:30] Wire format

> "Each frame: 2-byte length, 8-byte discriminant, 32-byte program ID, then borsh-encoded payload.
>
> The discriminant is BLAKE3 of the qualified Rust type name, truncated to 8 bytes. Two properties this gives us:
>
> 1. Reproducible from source code — no off-chain registry
> 2. Stable across versions — renaming a type changes the discriminant intentionally; renames are semver-breaking anyway
>
> The trailer is 3 bytes — `0xFF`, outcome code, reserved. The `0xFF` prefix makes trailers unambiguous against frame_len fields (which are u16 LE and never start with 0xFF for valid frames)."

Show: hex dump of an actual stream, annotated.

### [5:30 - 7:00] Code walkthrough

Show: VSCode or terminal with the code.

> "The Rust API. A user defines an event type with `#[derive(Event)]`."

Show: an `InsufficientFunds` struct with the derive macro.

> "The macro generates a `const DISCRIMINANT` and an `impl Event`. Inside the program, you call `emit_event!`."

Show: the `if balance < amount { emit_event!(InsufficientFunds { ... }); panic!(...); }` snippet.

> "On the host, the sequencer's `Program::execute` was modified to decode the journal as an event stream first, then optionally the `ProgramOutput`. Here's the patch."

Show: a diff of `nssa/src/program.rs::execute` — the old code vs the new code.

> "The receipt struct gains an `events` field, persisted to RocksDB in a new column family. The RPC trait gains `get_transaction_events`. About 200 lines of host-side code; 500 lines for the SDK; 400 for the reference indexer."

Show: tree view of files touched.

### [7:00 - 10:30] Live demo

> "Now let's see it run. I'm setting `RISC0_DEV_MODE=0` so proofs are generated for real."

Show: terminal. Type `export RISC0_DEV_MODE=0` then `just demo-events`.

> "First, we build everything. This takes about 4 minutes the first time because RISC0 has its own toolchain."

Show: build output streaming. Cut to fast-forward through to the build completion.

> "Sequencer is up. Now I'll submit the demo program."

Show: the program deployment output, the program_id.

> "Success path. Emit three events, complete normally."

Show: the command, then the events render.

> "Failure path. Emit two events, then panic. Notice the events are still there. The trailer is `Panicked`."

Show: the command, the events output, the receipt showing Rejected status.

> "Budget path. Emit events in a loop until we hit the 16 KiB limit. We get 327 events and a `BudgetExceeded` trailer."

Show: the truncated summary output.

> "And a control — a program with no events. We see zero events returned."

Show: the empty result.

> "Throughout, you can see in the sequencer log that proofs are being generated. Here's a `risc0_zkvm::prove` line."

Show: tail of `/tmp/events-demo-sequencer.log` with a `RISC0_DEV_MODE=0` proof generation line highlighted.

### [10:30 - 11:30] Indexer

> "The reference indexer polls the sequencer and inserts events into SQLite. Here's the schema."

Show: the SQL schema, briefly.

> "Now I query it. Total events:"

Show: `curl` to `/stats`, JSON output.

> "Filter by type:"

Show: `curl` to `/events?type=...`, the JSON array.

> "All 400 lines of indexer code. The wire format is intentionally simple enough that more sophisticated indexers — Subgraph-style — are an obvious next step."

### [11:30 - 12:00] Wrap

> "Trade-offs I want to call out:
>
> - Per-event commit is eager, not buffered. We pay one RISC0 commit_slice per event. Measured: ~300 cycles per small event, less than 0.001% of the session budget. We chose simplicity over micro-optimization.
> - The panic-hook approach requires programs to opt in by calling `install_panic_hook()`. We considered patching the RISC0 error path to recover the partial journal — that would be implicit but depends on undocumented RISC0 behavior. Explicit opt-in is the more durable contract.
> - We don't support cross-transaction event subscriptions in v1. Polling is enough for a reference indexer.
>
> The code is on GitHub, MIT-licensed. The wire format spec is `docs/event-format.md`. Reproducible demo is `just demo-events`. Thanks for watching."

Show: README, then a final title slide with repo URL.

## Production notes

- **Record at 1080p, 30fps.** Higher is wasted bandwidth.
- **Capture terminal at 1440x900** with a readable font (Iosevka or similar, 16pt).
- **Voice clean recording.** Use a real mic; phone audio kills credibility for a $1200 prize.
- **Edit cuts on silences.** Trim dead air. ~10 cuts total.
- **No background music.** This is a technical walkthrough, not a product launch.
- **Captions optional.** YouTube auto-captions are fine; manual captions are a plus.
- **Upload to YouTube unlisted**, link in the submission. Or use Loom. The prize spec says "narrated video walkthrough" — both work.

## What MUST be visible

To satisfy the explicit requirement "must show terminal output (including proof generation) to confirm `RISC0_DEV_MODE=0` was active":

1. The shell command exporting `RISC0_DEV_MODE=0`
2. A visible `risc0_zkvm` proof generation log line during a transaction
3. The `RISC0_DEV_MODE` env value displayed in the sequencer startup log (we add a one-line `info!` to log it)

We frame these clearly at minutes 7:00 and 9:30 of the script.

## What to AVOID

- **Skipping the build.** Speeding through is fine; cutting is suspicious. Show that you really compiled it.
- **Hidden errors.** If a command fails, redo the take. Don't gloss over.
- **Overly slick production.** Animations distract from the technical content.
- **AI-narrated voiceover.** The prize explicitly requires the builder to walk through. Use your own voice.
- **Reading documentation aloud.** Synthesize. The video is for someone who already read the README.
