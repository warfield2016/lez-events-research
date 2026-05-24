# 09 · Testing Plan

Every success criterion mapped to specific tests. The prize spec is explicit about test coverage; this is how we satisfy each line item.

## Coverage map (criterion → test file)

| Criterion (from prize) | Test |
|---|---|
| Deterministic encoding/decoding | `nssa_events/tests/roundtrip.rs::deterministic_encoding` |
| Event ordering | `nssa_events/tests/roundtrip.rs::ordering_preserved` |
| Size-limit behaviour | `nssa_events/tests/budget.rs::*` |
| Failure-path persistence | `integration_tests/tests/events_panic.rs::emit_then_panic` |
| Stable versioning | `nssa_events/tests/wire_format_vectors.rs::version_mismatch_rejected` |
| Stable ordering | `nssa_events/tests/wire_format_vectors.rs::frame_offsets_pinned` |
| Program attribution | `nssa_events/tests/roundtrip.rs::cross_program_attribution` |
| Documented schema strategy | `nssa_events/tests/discriminant.rs::discriminant_is_blake3_of_qualified_name` |
| Decoder/formatter | `tools/events_cli/tests/decode_cli.rs` |
| Available post-execution | `integration_tests/tests/events_rpc.rs::get_transaction_events` |
| Emittable on failure | `integration_tests/tests/events_panic.rs::events_visible_after_panic` |
| Module/SDK usability | `nssa_events/examples/quickstart.rs` (smoke-compiled in CI) |
| End-to-end with real sequencer | `integration_tests/tests/events_e2e.rs` (RISC0_DEV_MODE=0) |
| CI green on default branch | enforced via branch protection + required jobs |

## Test categorization

We organize tests into three categories with different runtime budgets:

| Category | Where | Runtime | When run |
|---|---|---|---|
| Unit | inside `nssa_events/src/`, `#[cfg(test)]` | < 1s total | every PR |
| Wire-format vectors | `nssa_events/tests/wire_format_vectors.rs` | < 1s total | every PR |
| Round-trip property tests | `nssa_events/tests/roundtrip.rs` | < 30s | every PR |
| Integration (zk-mode 1) | `integration_tests/tests/events_*.rs` | ~2 min | every PR |
| Integration (zk-mode 0) | `integration_tests/tests/events_e2e.rs` | ~5 min | demo job + nightly |

## Unit tests

Inside `nssa_events/src/`:

- `event.rs` — derive macro behavior, discriminant stability across crate versions
- `emit.rs` — frame byte layout for known inputs, lazy-header behavior
- `encoder.rs` — single-frame encoding, multi-frame encoding, edge sizes (1-byte payload, max-size payload)
- `decoder.rs` — happy path, panic trailer detection, budget-exceeded trailer, no-stream handling, invalid-stream cases (truncated, version mismatch, bad frame_len)
- `buffer.rs` — per-program byte-counter correctness across multiple emissions

These run as `cargo test -p nssa_events`. No RISC0 dependency, no host setup. Fast.

## Wire-format test vectors

`nssa_events/tests/wire_format_vectors.rs` contains hex-encoded byte vectors generated from the spec, asserting:

```rust
#[test]
fn empty_success_stream() {
    let bytes = hex!("4C 45 5A 45  01 00 00 00  00 00 00 00  FF 00 00");
    assert_eq!(bytes.len(), 15);
    match decode(&bytes) {
        DecodedStream::Success { events, output_offset } => {
            assert!(events.is_empty());
            assert_eq!(output_offset, 15);
        }
        other => panic!("expected Success, got {other:?}"),
    }
}

#[test]
fn version_mismatch_rejected() {
    // version byte changed from 0x01 to 0x02
    let bytes = hex!("4C 45 5A 45  02 00 00 00  00 00 00 00  FF 00 00");
    assert_eq!(decode(&bytes), DecodedStream::NoStream);
}

#[test]
fn pinned_frame_offset_for_single_event() {
    let event = TestEvent { value: 42 };
    let stream = build_stream(vec![&event]);
    // The first frame's discriminant starts at offset 14 (12 header + 2 frame_len)
    let expected_discriminant_offset = 14;
    assert_eq!(&stream[14..22], &TestEvent::DISCRIMINANT);
}
```

These vectors are committed to the repo and serve as the canonical reference for any third-party implementation of the wire format. Breaking changes to the spec must update these vectors with a corresponding version bump.

## Round-trip property tests

Using `proptest`:

```rust
proptest! {
    #[test]
    fn arbitrary_events_round_trip(events in arb_events()) {
        let bytes = build_stream(&events);
        let decoded = decode(&bytes);
        match decoded {
            DecodedStream::Success { events: decoded_events, .. } => {
                prop_assert_eq!(decoded_events.len(), events.len());
                for (orig, dec) in events.iter().zip(decoded_events.iter()) {
                    prop_assert_eq!(orig.discriminant, dec.discriminant);
                    prop_assert_eq!(&orig.payload, &dec.payload);
                }
            }
            other => prop_assert!(false, "expected Success, got {other:?}"),
        }
    }
}
```

`arb_events()` is a `proptest` strategy that generates vectors of `DecodedEvent` with random discriminants, program_ids, and payloads up to 256 bytes each, total ≤ 16 KiB.

## Budget tests

`nssa_events/tests/budget.rs`:

```rust
#[test]
fn exactly_at_budget_succeeds() {
    let event = pad_event_to(16384 - 15 - 2);  // exactly fills the budget
    let mut emitter = MockEmitter::new();
    emitter.emit(&event).unwrap();
    let stream = emitter.finish_success();
    assert_eq!(stream.len(), 16384);
}

#[test]
fn one_byte_over_budget_yields_budget_exceeded_trailer() {
    let event = pad_event_to(16385 - 15 - 2);  // one byte too big
    let mut emitter = MockEmitter::new();
    let result = emitter.emit(&event);
    assert_eq!(result, Err(EmitError::BudgetExceeded));
    let stream = emitter.finish_budget_exceeded();
    // The first 12 bytes are the header, then trailer is at the end
    assert!(stream.ends_with(&[0xFF, 0x02, 0x00]));
}

#[test]
fn many_small_events_accumulate_correctly() {
    let mut emitter = MockEmitter::new();
    // Each event = 2 (frame_len) + 40 (header) + 8 (payload) = 50 bytes
    // 16384 budget allows: ceil((16384 - 12 - 3) / 50) = 327 events
    for i in 0..327 {
        emitter.emit(&TestEvent { value: i }).unwrap();
    }
    assert!(matches!(emitter.emit(&TestEvent { value: 999 }), Err(EmitError::BudgetExceeded)));
}
```

`MockEmitter` is a test helper that simulates the per-program byte counter and `env::commit_slice` without RISC0 in the loop. It's the same code path; only the host side of `commit_slice` is mocked.

## Integration tests (zk-mode 1)

`integration_tests/tests/events_panic.rs`:

```rust
#[tokio::test]
async fn emit_then_panic_returns_events() -> Result<()> {
    let mut ctx = TestContext::new().await?;
    let demo_program_id = deploy_events_demo_program(&mut ctx).await?;

    let tx_hash = submit_invocation(
        &mut ctx,
        demo_program_id,
        DemoInstruction::EmitThenPanic { count: 3 },
    ).await?;

    wait_for_block(&ctx).await?;

    let events = ctx.rpc.get_transaction_events(tx_hash).await?;
    assert_eq!(events.len(), 3);
    for (i, ev) in events.iter().enumerate() {
        let parsed = DemoCounter::try_from(ev.payload.as_slice())?;
        assert_eq!(parsed.index, i as u32);
    }

    // Also check the receipt status is "Rejected" or equivalent
    let receipt = ctx.rpc.get_transaction_receipt(tx_hash).await?;
    assert!(matches!(receipt.status, TxStatus::Rejected | TxStatus::Failed));

    Ok(())
}
```

`integration_tests/tests/events_rpc.rs`:

```rust
#[tokio::test]
async fn get_transaction_events_returns_events_for_success() -> Result<()> { /* ... */ }
#[tokio::test]
async fn get_transaction_events_returns_404_for_unknown_hash() -> Result<()> { /* ... */ }
#[tokio::test]
async fn get_transaction_events_returns_empty_for_pre_events_program() -> Result<()> { /* ... */ }
```

`integration_tests/tests/events_ordering.rs`:

```rust
#[tokio::test]
async fn events_are_returned_in_emission_order() -> Result<()> { /* ... */ }
#[tokio::test]
async fn events_across_chained_calls_preserve_per_program_attribution() -> Result<()> { /* ... */ }
```

All run with `RISC0_DEV_MODE=1` for speed.

## Integration tests (zk-mode 0)

`integration_tests/tests/events_e2e.rs`:

```rust
#[tokio::test]
#[ignore = "requires RISC0_DEV_MODE=0; run with `cargo test --release -- --ignored events_e2e`"]
async fn events_e2e_with_real_proofs() -> Result<()> {
    // Same as events_panic.rs but exercising the privacy-preserving circuit
    // with RISC0_DEV_MODE=0 so proofs are actually generated and verified
    let mut ctx = TestContext::new_with_real_proofs().await?;
    let demo_program_id = deploy_events_demo_program(&mut ctx).await?;

    // Public path
    let tx_hash_public = submit_public(&mut ctx, demo_program_id, DemoInstruction::EmitOne).await?;
    wait_for_block(&ctx).await?;
    let events_public = ctx.rpc.get_transaction_events(tx_hash_public).await?;
    assert_eq!(events_public.len(), 1);

    // Private path
    let tx_hash_private = submit_private(&mut ctx, demo_program_id, DemoInstruction::EmitOne).await?;
    wait_for_block(&ctx).await?;
    let events_private = ctx.rpc.get_transaction_events(tx_hash_private).await?;
    assert_eq!(events_private.len(), 1);

    Ok(())
}
```

This test runs slow (~5 min for proof gen) but proves the privacy-circuit integration works under real proof generation. The prize requires the demo to work with `RISC0_DEV_MODE=0`, so this test is critical evidence.

## CLI tests

`tools/events_cli/tests/decode_cli.rs`:

```rust
#[test]
fn decode_command_with_hex_journal() {
    let journal_hex = "4C455A45 01000000 00000000 FF0000";  // empty success
    let output = run_cli(&["decode", "--hex", journal_hex, "--format", "json"]);
    let parsed: serde_json::Value = serde_json::from_str(&output).unwrap();
    assert_eq!(parsed["outcome"], "Success");
    assert!(parsed["events"].as_array().unwrap().is_empty());
}

#[test]
fn decode_command_renders_known_event_types() {
    let journal_hex = build_test_journal_hex(/* one InsufficientFunds event */);
    let output = run_cli(&["decode", "--hex", journal_hex]);
    assert!(output.contains("InsufficientFunds"));
    assert!(output.contains("requested:"));
}
```

## CI configuration

`.github/workflows/ci.yml` additions:

```yaml
jobs:
  events-unit:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - run: cargo test -p nssa_events --all-features

  events-integration-fast:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - run: RISC0_DEV_MODE=1 cargo test --release -p integration_tests events_

  events-e2e-slow:
    runs-on: ubuntu-latest
    timeout-minutes: 30
    steps:
      - uses: actions/checkout@v4
      - run: cargo test --release -p integration_tests -- --ignored events_e2e

  events-cycle-bench:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - run: RISC0_DEV_MODE=1 cargo run --release -p cycle_bench -- --filter events
```

All four jobs are required for the events feature branch. The slow E2E and cycle-bench jobs publish their results as workflow artifacts so reviewers see the numbers without rerunning.

## Test coverage targets

We target:

- `nssa_events/src/`: > 90% line coverage (measured by `cargo tarpaulin`)
- Integration tests cover every public RPC method
- One test per success criterion from the prize spec
- Zero `#[ignore]` tests in CI (the `events_e2e` is `#[ignore]` only because it's slow; the dedicated job runs it explicitly)
