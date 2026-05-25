# LEZ Structured Events — Design RFC + Reference Implementation

[![CI](https://github.com/warfield2016/lez-events-research/actions/workflows/ci.yml/badge.svg)](https://github.com/warfield2016/lez-events-research/actions/workflows/ci.yml)
[![Pages](https://github.com/warfield2016/lez-events-research/actions/workflows/pages.yml/badge.svg)](https://warfield2016.github.io/lez-events-research/)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

**🔗 Live interactive demo:** <https://warfield2016.github.io/lez-events-research/>

A complete design RFC for structured events in the [Logos Execution Zone (LEZ)](https://github.com/logos-blockchain/logos-execution-zone), with a working reference implementation. Independently developed in May 2026 as research toward [LP-0012](https://github.com/logos-co/lambda-prize/blob/main/prizes/LP-0012.md), and retained here as a public design reference for future LEZ-adjacent work.

## What's in the box

- **[`docs/`](docs/)** — 18-doc design package: architecture, wire format spec, failure semantics, SDK API, runtime integration, indexer, testing, cycle costs, demo, risk analysis, sprint plan, ecosystem fit, deployment
- **[`code/lez-events-core/`](code/lez-events-core/)** — Rust crate (no_std-compatible) with encoder/decoder, 11 unit tests, and a CID derivation suitable for cross-layer (Blockchain/Storage/Messaging) identity
- **[`site/`](site/)** — Static demo site: paste hex journal bytes, see decoded frames in your browser. JS decoder is byte-for-byte equivalent to the Rust canonical implementation (validated on every CI run)
- **[`.github/workflows/`](.github/workflows/)** — CI for Rust tests + JS conformance + auto-deploy of the demo to GitHub Pages

## Status

LP-0012 was **awarded to [bristinWild](https://github.com/bristinWild) on 2026-03-24** ([PR #14](https://github.com/logos-co/lambda-prize/pull/14)). Their winning implementation is the authoritative one and lives at [bristinWild/logos-execution-zone](https://github.com/bristinWild/logos-execution-zone).

This repository is **not a competing implementation**. It is:

1. An independent design analysis of the problem space
2. A side-by-side comparison with the awarded solution
3. A cross-layer architecture proposal informed by the Logos three-layer stack (Blockchain + Storage + Messaging) — see [docs/16_ECOSYSTEM_FIT.md](docs/16_ECOSYSTEM_FIT.md)
4. Reference material for future LEZ work (especially [LP-0011 Rust SDK](https://github.com/logos-co/lambda-prize/blob/main/prizes/LP-0011.md) when it opens, and [LP-0008](https://github.com/logos-co/lambda-prize/blob/main/prizes/LP-0008.md) which has overlapping cross-layer themes)

## Contents

The full design package is in [`docs/`](docs/). Start with [`docs/README.md`](docs/README.md) for navigation.

| # | Document | Purpose |
|---|---|---|
| 00 | [Executive Summary](docs/00_EXECUTIVE_SUMMARY.md) | Thesis, win strategy (historical), and what wins the prize |
| 01 | [LEZ Deep Dive](docs/01_LEZ_DEEP_DIVE.md) | NSSA, RISC0 zkVM, public/private execution, program model |
| 02 | [Prior Art Survey](docs/02_PRIOR_ART.md) | Solana, Ethereum, Cosmos, Anchor, NEAR, Substrate event models |
| 03 | [Event System Design](docs/03_EVENT_SYSTEM_DESIGN.md) | Architectural decision: incremental-journal model |
| 04 | [Failure Semantics](docs/04_FAILURE_SEMANTICS.md) | "Emit then fail" — the central technical problem |
| 05 | [Wire Format Spec](docs/05_WIRE_FORMAT_SPEC.md) | Deterministic on-the-wire encoding |
| 06 | [Rust SDK API](docs/06_RUST_SDK_API.md) | `emit_event!`, `#[derive(Event)]`, decoder library |
| 07 | [Runtime Integration](docs/07_RUNTIME_INTEGRATION.md) | Sequencer + RPC + storage changes |
| 08 | [Reference Indexer](docs/08_REFERENCE_INDEXER.md) | Minimal indexer demonstrating indexer-friendliness |
| 09 | [Testing Plan](docs/09_TESTING_PLAN.md) | Every success criterion mapped to a specific test |
| 10 | [CU Cost Benchmark](docs/10_CU_COST_BENCHMARK.md) | Methodology for measuring + documenting cost |
| 11 | [Demo Script](docs/11_DEMO_SCRIPT.md) | One-shot reproducible end-to-end demo (planned) |
| 12 | [Video Outline](docs/12_VIDEO_OUTLINE.md) | Narrated walkthrough plan |
| 13 | [Risk Analysis](docs/13_RISK_ANALYSIS.md) | What can fail + concrete mitigations |
| 14 | [Sprint Plan](docs/14_SPRINT_PLAN.md) | Day-by-day execution timeline |
| 15 | [Win Probability](docs/15_WIN_PROBABILITY.md) | Honest competitive analysis (historical) |
| 16 | [Ecosystem Fit](docs/16_ECOSYSTEM_FIT.md) | **Cross-layer reframe** after reviewing [build.logos.co](https://build.logos.co/) |
| 17 | [Deployment Plan](docs/17_DEPLOYMENT_PLAN.md) | GitHub + Vercel deployment plan for any future implementation |

## The central technical problem (one paragraph)

LEZ programs run inside the RISC0 zkVM and commit one `ProgramOutput` struct to a journal at the end of normal execution. If a program panics, no output is committed and state changes are correctly discarded — but any events emitted before the panic also vanish. The design challenge is framing the journal so that events committed earlier survive a later panic. Both this package and the winning solution converged on the same answer: a sentinel marker distinguishes a failure-journal from a success-journal, with events parseable in both cases. Where they diverge is on the wire-format choices (atomic-commit vs streaming, u32 vs BLAKE3 discriminants, in-frame vs sequencer-wrapped attribution); see [docs/16_ECOSYSTEM_FIT.md](docs/16_ECOSYSTEM_FIT.md) for a comparison table and a cross-layer alternative.

## How this package was produced

Built in one session against a fresh shallow clone of LEZ at commit `main@2026-05-22`, plus deep reading of:

- The [`logos-co/lambda-prize`](https://github.com/logos-co/lambda-prize) prize board
- [bristinWild's winning PR #14](https://github.com/logos-co/lambda-prize/pull/14) and the [reference implementation](https://github.com/bristinWild/logos-execution-zone)
- Open issues [#379](https://github.com/logos-blockchain/logos-execution-zone/issues/379) (TX observability), [#442](https://github.com/logos-blockchain/logos-execution-zone/issues/442) (receipts), [#443](https://github.com/logos-blockchain/logos-execution-zone/issues/443) (simulate_transaction)
- The [Logos Builder Hub](https://build.logos.co/) and [tech stack page](https://logos.co/tech-stack)

## License

MIT — matches the upstream LEZ project license. See [LICENSE](LICENSE).

## Attribution and credit

- The LP-0012 prize specification, success criteria, and prize structure are the work of the [IFT / Logos team](https://logos.co)
- The winning implementation referenced here is the work of [bristinWild](https://github.com/bristinWild)
- This design package is the work of [@warfield2016](https://github.com/warfield2016) (independent research, no IFT affiliation)
