# LP-0012 Research Package — Structured Events for LEZ

> **⚠️ STATUS CORRECTION (2026-05-24):** This prize is **CLOSED AND AWARDED**, not open.
> Spec at [`logos-co/lambda-prize/prizes/LP-0012.md`](https://github.com/logos-co/lambda-prize/blob/main/prizes/LP-0012.md) is titled "[CLOSED]".
> Winner: **bristinWild** via [PR #14](https://github.com/logos-co/lambda-prize/pull/14) merged 2026-03-24.
> Reference implementation: <https://github.com/bristinWild/logos-execution-zone>
> Two later attempts (PR #45 Gmin2, PR #46 lucylow) were rejected with "earlier submission accepted."
>
> **What this package is still good for:**
> 1. The LEZ deep dive ([01_LEZ_DEEP_DIVE.md](01_LEZ_DEEP_DIVE.md)) is reference material for any LEZ-adjacent work, including [LP-0008](project_lp0008_logos_agent.md)
> 2. The wire-format thinking ([04_FAILURE_SEMANTICS.md](04_FAILURE_SEMANTICS.md), [05_WIRE_FORMAT_SPEC.md](05_WIRE_FORMAT_SPEC.md)) transfers to any zkVM-based event prize
> 3. Comparison with bristinWild's actual winning design is educational — see "Design comparison" section below

**Prize (historical):** [LP-0012: Event/Log mechanism: Structured events for LEZ program execution](https://github.com/logos-co/lambda-prize/blob/main/prizes/LP-0012.md)
**Pool:** $1,200 USDC · **Effort:** Large · **Status:** **CLOSED** · **Winner:** bristinWild (2026-03-24)

## Design comparison: this package vs bristinWild's winning entry

| Aspect | This package's design | bristinWild's actual winning design |
|---|---|---|
| Discriminant | 8 bytes, `BLAKE3("lez-event:" \|\| qualified_name)[..8]` | 4 bytes, program-defined `u32` |
| Failure marker | `0xFF 0x01` trailer byte (3 bytes) | `0xDEAD_FA11` u32 sentinel |
| Failure API | Implicit via panic hook | Explicit `write_nssa_outputs_on_failure()` |
| Emission model | Streaming (per-event `commit_slice`) | Atomic (one commit at end, success or failure) |
| Attribution | Per-frame `program_id: [u32; 8]` | Sequencer wraps with `AttributedEvent` |
| Size budget | 16 KiB per transaction | 4 KiB per individual event |
| Wire framing | length-prefix + magic header + trailer | Simple `Vec<EventRecord>` borsh-encoded |

**Where my design was technically sound:** convergent identification that a sentinel/marker is the linchpin of the failure-path semantics.

**Where bristinWild's was better-tuned to LEZ taste:** atomic commit is simpler than streaming; explicit `_on_failure` API is clearer than implicit panic hook; u32 program-defined discriminants are less ceremonial than BLAKE3 (though they require coordination); 4 KiB per-event vs my 16 KiB per-tx limit is more conservative.

The lesson for future LP submissions: **simpler wins**.

**Where BOTH v1 designs missed the point:** neither considered cross-layer composability with Logos Storage (Codex) and Messaging (Waku). The Logos stack is explicitly a three-layer ecosystem — Blockchain + Storage + Messaging — and events should be a first-class message format flowing between all three. See [16_ECOSYSTEM_FIT.md](16_ECOSYSTEM_FIT.md) for the improved architecture. This thinking transfers directly to [LP-0008](file:///Users/warfield/.claude/projects/-Users-warfield-Python-experiments/memory/project_lp0008_logos_agent.md), which explicitly demands three-layer composition.

---


This package is the complete strategic + technical research for winning LP-0012. Built from a deep read of [`logos-blockchain/logos-execution-zone`](https://github.com/logos-blockchain/logos-execution-zone) at `main` (commit window of 2026-05-22, the day before the prize was opened).

## Read order

If you have **15 minutes**, read these:

1. [00_EXECUTIVE_SUMMARY.md](00_EXECUTIVE_SUMMARY.md) — TL;DR, the winning thesis, the unfair advantage
2. [04_FAILURE_SEMANTICS.md](04_FAILURE_SEMANTICS.md) — the one technical problem the prize is really testing
3. [15_WIN_PROBABILITY.md](15_WIN_PROBABILITY.md) — honest competitive assessment

If you have **two hours**, read the whole package in order.

## Documents

| # | Doc | Purpose |
|---|---|---|
| 00 | [Executive Summary](00_EXECUTIVE_SUMMARY.md) | Thesis, strategy, what wins this prize |
| 01 | [LEZ Deep Dive](01_LEZ_DEEP_DIVE.md) | NSSA, RISC0 zkVM, public/private execution, program model |
| 02 | [Prior Art Survey](02_PRIOR_ART.md) | Solana `logMessages`, Ethereum `LOG*`, Cosmos events, Anchor, Substrate |
| 03 | [Event System Design](03_EVENT_SYSTEM_DESIGN.md) | Architectural decision: incremental-journal model |
| 04 | [Failure Semantics](04_FAILURE_SEMANTICS.md) | "Emit then fail" — the central technical problem |
| 05 | [Wire Format Spec](05_WIRE_FORMAT_SPEC.md) | The deterministic on-the-wire encoding |
| 06 | [Rust SDK API](06_RUST_SDK_API.md) | `emit_event!`, `#[derive(Event)]`, decoder library |
| 07 | [Runtime Integration](07_RUNTIME_INTEGRATION.md) | Sequencer + RPC + storage changes |
| 08 | [Reference Indexer](08_REFERENCE_INDEXER.md) | Minimal indexer that proves indexer-friendliness |
| 09 | [Testing Plan](09_TESTING_PLAN.md) | Every success criterion mapped to specific tests |
| 10 | [CU Cost Benchmark](10_CU_COST_BENCHMARK.md) | Methodology for measuring + documenting cost |
| 11 | [Demo Script](11_DEMO_SCRIPT.md) | One-shot reproducible end-to-end demo |
| 12 | [Video Outline](12_VIDEO_OUTLINE.md) | Narrated walkthrough plan (12 minutes) |
| 13 | [Risk Analysis](13_RISK_ANALYSIS.md) | What can fail + concrete mitigations |
| 14 | [Sprint Plan](14_SPRINT_PLAN.md) | Day-by-day execution timeline |
| 15 | [Win Probability](15_WIN_PROBABILITY.md) | Honest competitive analysis |
| 16 | [Ecosystem Fit](16_ECOSYSTEM_FIT.md) | **POST-HOC REVISION:** cross-layer architecture re-evaluation after reading build.logos.co; both v1 designs were ecosystem-narrow |
| 17 | [Deployment Plan](17_DEPLOYMENT_PLAN.md) | **DEFERRED:** GitHub + Vercel deployment plan — fires when a core product exists (today: only docs do) |
| 18 | [Submission Checklist](18_SUBMISSION_CHECKLIST.md) | Gap analysis: what's done vs what's needed before submission, organized by destination (community RFC / v0.1.0 release / LP-0011 / LP-0012 v2) |

## Source artifacts

- LEZ repo (cloned shallow): `../lez-repo/` — read-only reference for design
- This package: `docs/` — strategy and design, **not** the implementation
- Implementation will live in a separate fork/branch when execution starts

## Naming convention used throughout

- **LEZ** — Logos Execution Zone (the blockchain)
- **NSSA** — the program model and account framework ("Nescience State..." per repo's `Nescience Node testnet` description)
- **LEE** — Logos Execution Environment (the runtime providing public/private state separation)
- **`nssa_core`** — guest-side crate, RISC-V `no_std`-compatible
- **`nssa`** — host-side crate, sequencer integration
- **`program_methods`** — workspace that builds guest ELFs
- **The journal** — the RISC Zero output channel a guest commits to via `env::commit`
- **`ProgramOutput`** — the single struct currently committed by every program
