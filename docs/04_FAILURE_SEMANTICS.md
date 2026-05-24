# 04 · Failure Semantics — The "Emit Then Fail" Problem

This is the central technical problem of the prize. Read this twice.

## The success criterion verbatim

> **Emittable on failure:** If a transaction fails (program aborts / returns error), events emitted prior to failure are still available to clients (i.e., not discarded with state reversion).

The prize example shows the exact scenario:

```rust
if balance < amount {
    emit_event(InsufficientFunds { account: ..., requested: amount, available: balance });
    panic!("Insufficient funds");
}
```

After this code runs, a client polling `get_transaction_events(hash)` must receive the `InsufficientFunds` event, while the transaction's state changes are correctly discarded (the panic prevented `ProgramOutput::write()`).

## Why this is harder than it looks

In every reasonable design, state changes (the `ProgramOutput` struct) and events flow through the same journal channel. RISC0 doesn't have separate "logs" and "outputs" — there's one journal of bytes. So we need a framing where events appear in the journal *before* the program-output struct, and we need a way to extract them whether or not the program completed normally.

Three things conspire to make this non-trivial:

1. **RISC0 panic behavior is not crisply documented** for the "executor returns `Err`" path. We need to know whether `session_info.journal` is accessible when `executor.execute()` errors.
2. **The host code throws away the journal on error.** `nssa/src/program.rs:75` does `.map_err(|e| NssaError::ProgramExecutionFailed(e.to_string()))` and never touches the journal again.
3. **A naive design** that uses `env::commit` for one big struct at the end doesn't write anything to the journal until commit time — so events emitted earlier would be lost on panic.

## The two viable approaches

### Approach A: Trust the executor error path

The host code is patched to *first* attempt to extract the journal from the error path. RISC0's `ExecutorImpl` may stash partial session info on failure; if so, we can grab it.

**Pros:** No guest-side changes. Programs just call `emit_event` and `panic!` as the prize example shows.

**Cons:**
- Behavior depends on undocumented RISC0 internals.
- Different RISC0 versions may handle this differently.
- The error path is implementation-private; we'd be reaching into `ExecutionError` variants.
- If RISC0 ever changes the error path, all programs break.

This is the *easy demo* path but the *fragile production* path. **We don't choose this.**

### Approach B: Convert panics to halts via a panic hook

The guest installs `std::panic::set_hook(...)` that:

1. Writes the panic trailer to the journal: `env::commit_slice(&[0xFF, 0x01])`
2. Optionally writes the panic message as a string via `env::log(...)` for human debugging
3. Calls `env::halt(1)` — RISC0 halts cleanly with `ExitCode::Halted(1)`

Now `executor.execute()` returns `Ok(SessionInfo { exit_code: ExitCode::Halted(1), journal, .. })` instead of `Err`. The host code reads the journal regardless of exit code. Events committed before the panic survive in the journal; the trailer byte tells the decoder "panicked".

**Pros:**
- Behavior is fully under our control
- Survives RISC0 version changes
- The contract is observable from the wire format alone
- Existing programs that don't use the events SDK are unaffected

**Cons:**
- Programs must opt in by calling `install_panic_hook()` once at start of `main`
- The panic hook adds a small CU cost per program (~few hundred cycles, measured in [10_CU_COST_BENCHMARK](10_CU_COST_BENCHMARK.md))

**This is the path we take.**

## The panic-hook implementation in detail

The implementation lives in `nssa_events/src/panic.rs`:

```rust
use std::panic::{set_hook, take_hook};
use risc0_zkvm::guest::env;

const PANIC_TRAILER: &[u8; 2] = &[0xFF, 0x01];

pub fn install_panic_hook() {
    let original = take_hook();
    set_hook(Box::new(move |info| {
        // Flush any pending events first (we flush eagerly in normal path, this is defensive)
        crate::buffer::flush_to_journal();

        // Write the panic trailer
        env::commit_slice(PANIC_TRAILER);

        // Log the human-readable panic (uses RISC0's debug channel, not journal)
        env::log(&format!("[panic] {info}"));

        // Run the original hook for any other side-effects
        original(info);

        // env::halt is called automatically by the Rust runtime after the hook returns;
        // RISC0's guest entry point converts unwound panics to ExitCode::Halted(1)
    }));
}
```

A subtle but important point: `env::commit_slice` MUST be called before the original hook runs, because the original hook might call `panic::abort` which terminates without flushing. By committing before delegating, we guarantee the trailer lands.

The `flush_to_journal` is defensive because the normal emission path already commits each event immediately (we don't buffer; see [06_RUST_SDK_API.md](06_RUST_SDK_API.md) — buffer-or-eager is a fork point in the design). The defensive flush is a no-op in the eager-emit mode.

## What about errors that aren't panics?

A program can `return` early without panicking — for example:

```rust
fn main() {
    let input = read_nssa_inputs::<MyInstruction>();

    if !preconditions_met(&input) {
        emit_event!(PreconditionFailed { reason: "x" });
        return;  // ← no panic, but no ProgramOutput::write either
    }

    // ... normal path
}
```

In this case the panic hook doesn't fire. We need to handle "no trailer found" as a third state. The decoder treats absence-of-trailer as **`Panicked`** for simplicity — semantically the program ended abnormally, regardless of whether it panicked or just returned early. The behavior is identical from the chain's perspective: state changes are not committed, events are.

For programs that want to explicitly signal "I'm exiting cleanly without state changes," we provide:

```rust
nssa_events::commit_no_state_changes();  // writes 0xFF 0x00 trailer
```

But this is an advanced API. Most programs panic or complete normally.

## What about budget overrun?

When `emit_event!` would push the cumulative event byte count past 16 KiB, the macro instead:

1. Commits the budget-exceeded trailer: `env::commit_slice(&[0xFF, 0x02])`
2. Calls `env::halt(2)` directly

The program never returns to user code. Decoder sees the trailer and reports `BudgetExceeded`. Same state-discard behavior as panic.

Why immediate halt rather than continuing without emitting: continuing creates a footgun where programs silently drop events at high volume. A deterministic halt forces the program author to either reduce event count or refactor.

## What about RISC0 session limit?

A program that runs over `MAX_NUM_CYCLES_PUBLIC_EXECUTION` (32M cycles) gets `ExitCode::SessionLimit`. The journal up to that point is preserved by RISC0 itself (documented behavior). Our decoder sees no trailer; reports `Panicked`. The receipt records the underlying cause via the `exit_code` field separately.

## What about RISC0 system splits?

`ExitCode::SystemSplit` is a host-initiated pause. The journal is preserved but the program isn't done. We never expect this in LEZ's public-execution path (the sequencer always runs to completion). If it happens, treat as `Panicked` — caller will retry.

## The complete state machine

```
Guest program lifecycle:
  start
    ↓
  install_panic_hook()
    ↓
  read_nssa_inputs()
    ↓
  user code  ─── emit_event!(...)  ─── commits one frame to journal
    ↓
  ├── normal return ──→ ProgramOutput::write()
  │                       └── env::commit(0xFF, 0x00, ProgramOutput bytes)
  │                                    (success trailer prefixes the output)
  │                       exit_code = Halted(0)
  │
  ├── panic ──→ panic hook fires
  │              └── env::commit_slice(0xFF, 0x01)
  │              └── env::halt(1)
  │                       exit_code = Halted(1)
  │
  ├── early return ──→ no trailer committed
  │                       exit_code = Halted(0) but no ProgramOutput
  │                       (decoder treats as Panicked since no trailer found)
  │
  └── budget exceeded ──→ emit_event! commits 0xFF, 0x02 then halts(2)
                            exit_code = Halted(2)
```

## What the host sees

Host code (refactored from current `nssa/src/program.rs::execute`):

```rust
let session_info = match executor.execute(env, self.elf()) {
    Ok(info) => info,
    Err(e) => {
        // RISC0 returned an error not because of guest panic (we caught those)
        // but for a host-side reason: bad ELF, IO error, etc. Surface it.
        return Err(NssaError::ProgramExecutionFailed(e.to_string()));
    }
};

let stream = nssa_events::decode(&session_info.journal.bytes);

let program_output = match &stream {
    DecodedStream::Success { output_offset, .. } => {
        let output_bytes = &session_info.journal.bytes[*output_offset..];
        Some(risc0_zkvm::serde::from_slice(output_bytes).map_err(|e| /* ... */)?)
    }
    _ => None,  // Panicked / BudgetExceeded / NoStream
};

let events: Vec<DecodedEvent> = stream.events();

Ok(ExecutionResult {
    output: program_output,
    events,
    exit_code: session_info.exit_code,
})
```

The new `ExecutionResult` type replaces today's `Result<ProgramOutput, NssaError>` return. The sequencer-core code consumes it: if `output` is `Some`, the transaction commits its state changes; if `None`, it doesn't. Events are stored either way.

## Backward compatibility

A pre-events program (no panic hook, no event emission) commits exactly one thing to the journal: the `ProgramOutput` via `env::commit(&self)`. The decoder's first check is `if !journal.starts_with(b"LEZE") { return DecodedStream::NoStream }`. So pre-existing programs decode as `NoStream` and the host code falls back to the existing `journal.decode::<ProgramOutput>()` path.

This is critical for incremental adoption: we don't need to recompile every existing program to ship the system. Adoption is per-program.

## What can still go wrong

Three edge cases we test explicitly in [09_TESTING_PLAN.md](09_TESTING_PLAN.md):

1. **Panic during panic hook.** If our panic hook itself panics, we get a double-panic abort. Defense: the hook avoids allocation in the hot path; the trailer is a `&'static [u8]`.
2. **`env::halt` not honored after `set_hook`.** RISC0 documents that user halts work after panic hooks; we test it explicitly.
3. **Journal write while inside the panic hook fails.** Unlikely (RISC0 doesn't impose limits on commit_slice from within a hook) but we test it with a forced OOM scenario.
