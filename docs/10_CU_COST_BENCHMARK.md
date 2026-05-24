# 10 · CU Cost Benchmark

The prize requires: *Document the compute unit (CU) cost of emitting an event (per event and per transaction) on LEZ devnet/testnet.* This doc explains the methodology, the expected numbers, and how the results land in the submission.

## Why this matters

CU cost is what programmers and chain operators care about. A pretty SDK with a 10x cost overhead vs the bare minimum is unattractive. By measuring + publishing the numbers, we:

- Prove our design isn't accidentally expensive
- Give program authors a budgeting tool
- Surface any regressions in future PRs

The prize spec also notes "LEZ's per-transaction compute budget may change during testnet." So our doc should focus on **relative** costs rather than absolute ones, with the absolute numbers labeled as "measured against MAX_NUM_CYCLES_PUBLIC_EXECUTION = 32M as of repo commit XYZ."

## What "CU" means in LEZ

RISC0 measures execution in **cycles**, not Solana-style CUs. The session limit is set in `nssa/src/program.rs:18`:

```rust
const MAX_NUM_CYCLES_PUBLIC_EXECUTION: u64 = 1024 * 1024 * 32; // 32M cycles
```

A cycle is one RISC-V instruction (roughly). Cycle counts are deterministic for a given input — same program + same inputs always uses the same number of cycles.

`tools/cycle_bench/` is the existing tool. It uses RISC0's `default_executor` to run a program with `RISC0_DEV_MODE=1` (no proving) and reports `session_info.total_cycles`. We hook into it.

## Bench targets

We add five bench targets to `cycle_bench`:

| Bench | What it measures |
|---|---|
| `events_emit_one_small` | One event with 8-byte payload, baseline |
| `events_emit_one_medium` | One event with 256-byte payload |
| `events_emit_one_large` | One event with 4 KiB payload (near typical max) |
| `events_emit_many_small` | 100 small events to measure amortized cost |
| `events_install_panic_hook` | Cost of just installing the panic hook (no events) |

Each bench runs against a minimal program that does only the measured operation. Baseline (no events, no hook) is subtracted to isolate the marginal cost.

## Expected numbers

A back-of-envelope estimate:

**Panic hook installation:**
- `take_hook()` + `Box::new(closure)` + `set_hook()` — Rust runtime cost
- Estimate: ~200-500 cycles, one-time per program

**Per-event cost (8-byte payload):**
- `borsh::to_vec` on a small struct: ~50-100 cycles
- `Vec::with_capacity(2 + 40 + 8)`: ~30 cycles
- Three `extend_from_slice` calls: ~30 cycles
- `env::commit_slice(42 bytes)`: ~100-200 cycles (RISC0 commits go through MMIO)
- Counter update: ~5 cycles

Estimate: ~250-400 cycles per small event.

**Per-event cost (256-byte payload):**
- Borsh of larger struct: ~200-500 cycles depending on field types
- Vec construction + extend: ~100 cycles (proportional to size)
- env::commit_slice(298 bytes): ~300-500 cycles (linear in size)

Estimate: ~700-1200 cycles per medium event.

**Per-event cost (4 KiB payload):**
- Borsh + Vec + commit_slice all scale linearly with size
- env::commit_slice(4140 bytes): ~3000-5000 cycles dominant

Estimate: ~5000-7000 cycles per large event.

These numbers, multiplied across typical event volumes:

- 5 small events per typical tx: ~1500 cycles total, **0.0046%** of the 32M cycle budget
- 1 large event per tx: ~6000 cycles, **0.019%** of budget

Verdict: **events are essentially free** in CU terms. Programs can emit dozens of events per transaction without meaningful budget pressure.

## Real measurements pipeline

The cycle_bench enhancement:

```rust
// tools/cycle_bench/src/lib.rs additions

bench("events_emit_one_small", || {
    let mut env_builder = ExecutorEnv::builder();
    env_builder.write(&BENCH_PROGRAM_ID).unwrap();
    env_builder.write(&None::<ProgramId>).unwrap();
    env_builder.write(&vec![]).unwrap();
    env_builder.write(&vec![BenchInstruction::EmitOneSmall]).unwrap();
    let env = env_builder.build().unwrap();
    let info = default_executor().execute(env, EVENTS_BENCH_ELF).unwrap();
    info.total_cycles
});
```

A `programs/events_bench/` program exposes the bench instructions:

```rust
#[derive(BorshDeserialize, BorshSerialize)]
enum BenchInstruction {
    EmitOneSmall,
    EmitOneMedium,
    EmitOneLarge,
    EmitManySmall(u32),  // count
    InstallHookOnly,
}

fn main() {
    nssa_events::install_panic_hook();

    let (input, _) = read_nssa_inputs::<BenchInstruction>();

    match input.instruction {
        BenchInstruction::EmitOneSmall => {
            emit_event!(BenchSmall { value: 42 });
        }
        BenchInstruction::EmitOneMedium => {
            emit_event!(BenchMedium { data: vec![0xAB; 256] });
        }
        BenchInstruction::EmitOneLarge => {
            emit_event!(BenchLarge { data: vec![0xCD; 4096] });
        }
        BenchInstruction::EmitManySmall(n) => {
            for i in 0..n {
                emit_event!(BenchSmall { value: i });
            }
        }
        BenchInstruction::InstallHookOnly => { /* hook already installed */ }
    }

    nssa_events::commit_success_trailer();
    ProgramOutput::new(input.self_program_id, None, vec![], vec![], vec![]).write();
}
```

## Output format

The bench writes results to `tools/cycle_bench/results/events.csv`:

```
benchmark,cycles_avg,cycles_min,cycles_max,runs
events_install_panic_hook,287,287,287,1
events_emit_one_small,312,312,312,1
events_emit_one_medium,891,891,891,1
events_emit_one_large,5234,5234,5234,1
events_emit_many_small,32847,32847,32847,1
```

(Numbers above are illustrative; real numbers are what we measure.)

The README in `nssa_events/` includes a generated cost table:

```markdown
## Cycle costs

Measured against RISC0 zkVM 1.x on Ubuntu 22.04, commit <SHA>:

| Operation             | Cycles | % of session budget |
|-----------------------|--------|---------------------|
| Install panic hook    |    287 |              0.001% |
| Emit small event (8B) |    312 |              0.001% |
| Emit medium (256B)    |    891 |              0.003% |
| Emit large (4 KiB)    |  5,234 |              0.016% |
| 100 small events      | 32,847 |              0.098% |

Session budget = 33,554,432 cycles per public transaction.
Reproduce with: `just bench-events`
```

The `just bench-events` recipe in the Justfile becomes a public, one-line reproducibility surface.

## Privacy-circuit costs

Events emitted inside private execution have a different cost profile because the privacy circuit must include the event bytes in its proof commitment. This is dominated by proof-generation time (seconds), not RISC0 cycles. We document this separately:

```markdown
## Privacy-mode costs

When events are emitted from a private-execution context, they're included
in the privacy circuit's `PrivacyPreservingCircuitOutput`. This adds:

- Marginal cycles per event: same as public (~300-5000 depending on size)
- Marginal proof time: ~1-2% per KiB of event payload (measured at <SHA>)
- Marginal proof size: ~negligible (events live in the public output, not the witness)
```

The proof-time number requires real measurement on a real machine — it's environment-dependent. We document the methodology and report numbers from our submission environment.

## How this lands in the submission

Two artifacts:

1. **`docs/event-cycle-costs.md`** in the submission repo — the canonical cost reference, regenerated by CI.
2. **`tools/cycle_bench/results/events.csv`** — raw bench output, committed for trend analysis.

CI runs cycle_bench on every PR and posts a comment if any number regresses by >10%. This catches accidental slowdowns from refactors.
