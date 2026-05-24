# 13 · Risk Analysis

What can derail the submission, ranked by impact × likelihood, with concrete mitigations.

## Top tier (could lose the prize)

### R1 — Someone else submits first

**Likelihood:** Medium · **Impact:** Total loss

The prize is first-come-first-served. The repo has 26 forks and 85 open issues, and adjacent λPrizes (receipts #442, simulate_tx #443) are already in flight by different builders. A diligent solo dev could ship this in 7-10 days.

**Mitigations:**

- Start within 72 hours of opening the prize
- Move with discipline; don't goldplate
- Submit a draft PR for review *before* the full submission, signalling work-in-progress publicly (this may discourage parallel attempts and ALSO surfaces design feedback early)
- Reach out in the relevant Discord / forum: "I'm working on LP-0012, here's my plan" — establishes priority of intent even if it doesn't formally claim the prize

**Note:** Without a formal claim mechanism, "I'm working on it" doesn't reserve the prize. The submission that lands first and meets criteria wins. **Speed matters more than perfection.**

### R2 — RISC0 panic-hook + journal interaction subtler than assumed

**Likelihood:** Low-Medium · **Impact:** Forces a redesign

We're assuming `std::panic::set_hook` callbacks can call `env::commit_slice` and that `env::halt(1)` properly halts after the hook returns. If RISC0 has subtleties around panic-during-panic, allocator-during-panic, or hook-ordering with the Rust runtime, our central design may need a rework.

**Mitigations:**

- **Day 1 prototype**: build a minimal program with a panic hook that emits one byte before halting. Verify the journal contains that byte after execution. Do this BEFORE writing any other code. Two-hour scope.
- Have a fallback: if hook doesn't work, switch to **Approach A from [04_FAILURE_SEMANTICS.md](04_FAILURE_SEMANTICS.md)** — patch the host to extract partial journal from `ExecutorError`. Less elegant but salvages the design.
- Read RISC0 source directly to confirm the contract; don't rely on docs alone.

### R3 — Evaluator disagrees with our framing choice

**Likelihood:** Low · **Impact:** Fail eval, redo

A reviewer might object to: "events live inside the journal" (vs. side channel), "trailer-byte semantics" (vs. explicit struct), "16 KiB budget" (vs. unbounded), "BLAKE3 discriminant" (vs. SHA256).

The prize spec says: "multiple plausible designs with important trade-offs... we want builders to propose and implement competing approaches." So design choices are explicitly the builder's call. But there's a non-zero chance an evaluator rejects on aesthetic grounds.

**Mitigations:**

- Document every design choice with trade-offs in `docs/event-format.md` — let the reviewer see we understood the alternatives
- Have a "rationale" appendix in the spec that pre-empts objections
- If a reviewer asks for changes, be willing to swap (e.g., SHA256 for BLAKE3 is a 1-hour change)

## High tier (slows submission or risks partial criteria)

### R4 — PR #442 (receipts) merges in a non-obvious shape

**Likelihood:** Medium · **Impact:** Need to adapt integration

We design assuming `TxReceipt` has the shape from #442's current PR description. If maintainers ask for changes before merge — different field names, different storage layout — our integration must adapt.

**Mitigations:**

- Build against the standalone fallback (Strategy A in [07_RUNTIME_INTEGRATION.md](07_RUNTIME_INTEGRATION.md)) so we don't block on #442's shape
- Watch #442 daily; rebase if it merges before our submission
- Our submission's PR description offers BOTH integration paths (standalone or extending merged receipts) so the reviewer can pick

### R5 — CI on fork PRs blocks demo

**Likelihood:** Medium · **Impact:** Demo doesn't run for reviewers

Issue #417 is about CI permissions on fork PRs. If CI cannot run on our fork's PR, the "CI must be green" criterion is impossible to satisfy.

**Mitigations:**

- Fork the repo to our own GitHub org
- Run CI ourselves and publish badges to the PR description
- Provide screenshot of green CI in the submission README

### R6 — RISC0 toolchain version drift

**Likelihood:** Low · **Impact:** Build breaks for reviewers

The repo's `rust-toolchain.toml` pins a specific Rust version. If RISC0 ships an incompatible version during our work, builds break.

**Mitigations:**

- Pin to the exact `rust-toolchain.toml` versions in our docs
- Test on a clean machine before submission
- Include exact RISC0 version in the README ("tested with rzup install <version>")

### R7 — Privacy circuit integration is bigger than estimated

**Likelihood:** Medium · **Impact:** Drops the "private execution" success criterion

The privacy circuit is actively being refactored (#469 closed, more in flight). Our event-bytes-forwarding patch in `output.rs` may collide with their work.

**Mitigations:**

- For v1, ship only public-execution event support
- Document the privacy-mode design but leave the privacy-circuit patch as a TODO comment
- The prize allows for "public and, where relevant, privacy-preserving execution environments" — emphasis on **where relevant**. We argue public coverage is sufficient if the privacy path is well-designed but unimplemented

This may cost us a reviewer note but not the prize, given the spec's framing.

## Medium tier (cost time but don't lose the prize)

### R8 — Demo script flaky on non-Ubuntu

**Likelihood:** Medium · **Impact:** Reviewer reports "doesn't reproduce"

The demo script targets Ubuntu primarily. macOS works but has different `pkill` flags, `sed` versions, etc. Windows is unsupported (RISC0 issue, not ours).

**Mitigations:**

- Test on Ubuntu 22.04 AND macOS 14
- Use cross-platform shell idioms (`pkill -f` works on both)
- Document Windows as "WSL only"

### R9 — Cycle bench results unreproducible

**Likelihood:** Low · **Impact:** Reviewer questions performance claims

If our published cycle numbers don't match what a reviewer measures, credibility takes a hit.

**Mitigations:**

- Pin RISC0 version in the bench docs
- Commit the bench results CSV with hardware specs noted
- Frame numbers as "measured on <env>" not absolute claims

### R10 — Borsh deterministic-encoding gotchas

**Likelihood:** Low · **Impact:** Inter-validator divergence (catastrophic if it ships)

Borsh is deterministic in theory, but specific Rust types (HashMaps, HashSets) have non-deterministic iteration order even when borsh-encoded.

**Mitigations:**

- Document forbidden types in event payloads: `HashMap`, `HashSet`, anything with non-deterministic iteration
- Lint rule (or test) that rejects event types containing those
- Recommend `BTreeMap`/`BTreeSet` as ordered alternatives

### R11 — Test infrastructure breaks under load

**Likelihood:** Low · **Impact:** Flaky CI

Integration tests spin up a sequencer per-test. Resource contention on CI machines can cause flakes.

**Mitigations:**

- Use a global test-scoped sequencer when possible
- Run tests serially in CI (`--test-threads=1`)
- Aggressive timeouts with clear error messages

## Low tier (worth knowing about, low impact)

### R12 — Documentation drift

The wire format spec must stay in sync with the implementation. A spec/code mismatch erodes trust.

**Mitigation:** the test vectors are the canonical spec — any code change that affects bytes must update vectors, which forces a doc review.

### R13 — Naming bikeshedding

`emit_event!` vs `event!` vs `log_event!`. `nssa_events` vs `lez_events` vs `events_sdk`. Doesn't affect technical correctness.

**Mitigation:** pick one early, stick with it. The README explains the choice (`nssa_events` matches the existing `nssa_core` / `nssa` workspace naming).

### R14 — Reviewer asks for features we cut

Subscriptions, indexed fields, JSON-schema metadata — all explicitly cut. A reviewer might ask "why not also?"

**Mitigation:** the "non-goals" section in each design doc pre-empts these. Frame as "out of scope per prize spec; future LP candidate."

## The mitigation roadmap

The single highest-value action is **R2's day-1 prototype** — the panic-hook journal-survival experiment. Two hours of work that de-risks the entire architecture. If it fails, we have 9 days left to redesign instead of finding out in week 2.

The second highest is **R1 mitigation** — start fast. The doc package you're reading is part of that mitigation: it lets day-1 implementation start instantly without further design work.
