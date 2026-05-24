# 07 · Runtime Integration

The non-SDK changes: sequencer patches, storage, RPC. These are smaller in scope but more politically sensitive because they touch shared infrastructure.

## Surface area summary

| File | Change | LoC estimate |
|---|---|---|
| `nssa/src/program.rs` | `Program::execute` returns `ExecutionResult` instead of `ProgramOutput`; reads journal regardless of exit code | ~60 |
| `nssa/src/lib.rs` | Re-export `ExecutionResult` + new error variants | ~10 |
| `nssa/Cargo.toml` | Add `nssa_events` dep with `host` feature | 2 |
| `common/src/receipt.rs` | Add `events: Vec<DecodedEvent>` to `TxReceipt` (extends #442's design) | ~15 |
| `common/Cargo.toml` | Re-export `DecodedEvent` from `nssa_events::decoder` | 2 |
| `sequencer/core/src/lib.rs` | Wire events into receipt persistence; store events even on tx failure | ~50 |
| `sequencer/service/src/service.rs` | `get_transaction_events` RPC method | ~30 |
| `sequencer/service/rpc/src/lib.rs` | RPC trait method definition | ~5 |
| `sequencer/service/protocol/src/lib.rs` | Re-export event types in the public protocol | ~5 |
| `storage/src/sequencer/mod.rs` | New `cf_events_by_tx` column family (or extend `cf_rejected_tx`) | ~30 |
| `nssa_events/Cargo.toml` | New workspace member | n/a |

Total: ~210 lines of new code across 9 files, plus the new `nssa_events` crate (~500 LoC).

## The `ExecutionResult` type

Replaces `Result<ProgramOutput, NssaError>` as the return of `Program::execute`:

```rust
pub struct ExecutionResult {
    /// `Some` only if the program completed normally and committed its output.
    pub output: Option<ProgramOutput>,
    /// Events emitted prior to outcome resolution. Present even when output is None.
    pub events: Vec<DecodedEvent>,
    /// Outcome of the execution; mirrors the trailer or absence thereof.
    pub outcome: ExecutionOutcome,
    /// RISC0 exit code, for diagnostics.
    pub exit_code: ExitCode,
}

pub enum ExecutionOutcome {
    Success,
    Panicked { message: Option<String> },
    BudgetExceeded,
    SessionLimit,
    NoStream,                       // legacy program, no events; output is in journal directly
    Invalid { reason: InvalidReason },
}
```

Sequencer callers consume the result as:

```rust
let result = program.execute(...)?;

match &result.outcome {
    ExecutionOutcome::Success => {
        let output = result.output.unwrap();
        // commit state changes
        apply_state_changes(state, &output);
    }
    ExecutionOutcome::NoStream => {
        // Legacy program with no event stream. Output should still be in journal.
        let output = result.output.unwrap();
        apply_state_changes(state, &output);
    }
    ExecutionOutcome::Panicked { .. }
    | ExecutionOutcome::BudgetExceeded
    | ExecutionOutcome::SessionLimit
    | ExecutionOutcome::Invalid { .. } => {
        // No state changes applied. Events are still recorded in the receipt.
    }
}

// Events recorded into the receipt regardless of outcome
receipt.events = result.events;
```

This is the key behavior shift: **events are first-class outputs of execution**, parallel to (not subordinate to) the `ProgramOutput`.

## Patch to `Program::execute`

```rust
pub(crate) fn execute(
    &self,
    caller_program_id: Option<ProgramId>,
    pre_states: &[AccountWithMetadata],
    instruction_data: &InstructionData,
) -> Result<ExecutionResult, NssaError> {
    let mut env_builder = ExecutorEnv::builder();
    env_builder.session_limit(Some(MAX_NUM_CYCLES_PUBLIC_EXECUTION));
    Self::write_inputs(self.id, caller_program_id, pre_states, instruction_data, &mut env_builder)?;
    let env = env_builder.build().unwrap();

    let executor = default_executor();
    let session_info = match executor.execute(env, self.elf()) {
        Ok(info) => info,
        Err(e) => {
            // Host-level error (bad ELF, IO, etc.) — not a guest panic
            // Guest panics are caught by the SDK's panic hook and become Halted(1).
            return Err(NssaError::ProgramExecutionFailed(e.to_string()));
        }
    };

    let stream = nssa_events::decoder::decode(&session_info.journal.bytes);

    let outcome = match &stream {
        DecodedStream::Success { .. } => ExecutionOutcome::Success,
        DecodedStream::Panicked { .. } => ExecutionOutcome::Panicked { message: None },
        DecodedStream::BudgetExceeded { .. } => ExecutionOutcome::BudgetExceeded,
        DecodedStream::ExplicitNoStateChange { .. } => ExecutionOutcome::Success,  // intentional no-op
        DecodedStream::NoStream => ExecutionOutcome::NoStream,
        DecodedStream::Invalid { reason, .. } => ExecutionOutcome::Invalid { reason: reason.clone() },
    };

    let output = match &stream {
        DecodedStream::Success { output_offset, .. } | DecodedStream::ExplicitNoStateChange { .. } => {
            let output_bytes = &session_info.journal.bytes[*output_offset..];
            if output_bytes.is_empty() {
                None
            } else {
                Some(risc0_zkvm::serde::from_slice(output_bytes)
                    .map_err(|e| NssaError::ProgramExecutionFailed(e.to_string()))?)
            }
        }
        DecodedStream::NoStream => {
            // Legacy: decode the whole journal as ProgramOutput
            Some(session_info.journal.decode()
                .map_err(|e| NssaError::ProgramExecutionFailed(e.to_string()))?)
        }
        _ => None,
    };

    Ok(ExecutionResult {
        output,
        events: stream.events(),
        outcome,
        exit_code: session_info.exit_code,
    })
}
```

Key properties:

- **Backward compatible**: pre-events programs hit the `NoStream` branch and decode exactly as before.
- **Single-path**: no special-casing of panic in the host code; all info comes from the journal.
- **Host errors still propagate**: bad ELFs, mismatched inputs, etc. surface as `Err(NssaError)` and the caller handles them; guest-side panics never reach this branch.

## Storage: persisting events

Two storage strategies, ordered by preference:

### Strategy A (preferred): Extend the receipts column family

Issue #442 adds `cf_rejected_tx` for rejection records. We add events to the normal receipt path:

```rust
// storage/src/sequencer/mod.rs

pub const CF_TX_EVENTS: &str = "tx_events";

pub fn put_tx_events(&self, tx_hash: HashType, events: &[DecodedEvent]) -> Result<()> {
    let bytes = borsh::to_vec(&events)?;
    self.put_cf(CF_TX_EVENTS, tx_hash.as_bytes(), &bytes)
}

pub fn get_tx_events(&self, tx_hash: HashType) -> Result<Option<Vec<DecodedEvent>>> {
    self.get_cf(CF_TX_EVENTS, tx_hash.as_bytes())?
        .map(|b| Ok(borsh::from_slice(&b)?))
        .transpose()
}
```

This is a separate column family so existing `cf_blocks` / `cf_rejected_tx` queries don't pull event data unnecessarily.

### Strategy B (fallback): Embed events in the existing receipt struct

If #442 merges before we ship, we extend `TxReceipt`:

```rust
// common/src/receipt.rs (extending #442)

pub struct TxReceipt {
    pub tx_hash: HashType,
    pub status: TxStatus,
    pub error: Option<String>,
    pub block_id: Option<BlockId>,
    pub block_hash: Option<HashType>,
    pub timestamp: Option<u64>,
    pub events: Vec<DecodedEvent>,    // NEW
}
```

Same on-disk impact (events live inside the receipt blob), simpler integration.

Decision: we implement Strategy A as the standalone fallback and document the Strategy B migration in the PR description.

## RPC: the new method

```rust
// sequencer/service/rpc/src/lib.rs

#[rpc(server, client, namespace = "lez")]
pub trait Rpc {
    // …existing methods…

    #[method(name = "getTransactionEvents")]
    async fn get_transaction_events(
        &self,
        tx_hash: HashType,
    ) -> Result<Vec<DecodedEvent>, ErrorObjectOwned>;
}
```

Implementation:

```rust
// sequencer/service/src/service.rs

async fn get_transaction_events(
    &self,
    tx_hash: HashType,
) -> Result<Vec<DecodedEvent>, ErrorObjectOwned> {
    let sequencer = self.sequencer.lock().await;
    sequencer
        .storage()
        .get_tx_events(tx_hash)
        .map_err(|e| internal_error(&e))?
        .ok_or_else(|| ErrorObjectOwned::owned(
            NOT_FOUND_ERROR_CODE,
            format!("Transaction events not found for hash {tx_hash:?}"),
            None::<()>,
        ))
}
```

A second method for ergonomics:

```rust
#[method(name = "getTransactionEventsBatch")]
async fn get_transaction_events_batch(
    &self,
    tx_hashes: Vec<HashType>,
) -> Result<HashMap<HashType, Vec<DecodedEvent>>, ErrorObjectOwned>;
```

Used by indexers to backfill blocks of transactions efficiently.

## Block-production wiring

In `sequencer/core/src/lib.rs::build_block_from_mempool`, the per-tx execution loop currently looks like:

```rust
for tx in mempool_txs {
    match self.state.transition_from_public_transaction(tx, ..., ...) {
        Ok(nssa_tx) => valid_transactions.push(nssa_tx),
        Err(e) => { error!("..."); /* dropped */ }
    }
}
```

We change this to capture events in both branches:

```rust
for tx in mempool_txs {
    let tx_hash = tx.hash();

    match self.state.transition_from_public_transaction_with_events(tx, ..., ...) {
        Ok((nssa_tx, events)) => {
            valid_transactions.push(nssa_tx);
            self.storage.put_tx_events(tx_hash, &events)?;
        }
        Err((e, events)) => {
            // events are still recorded
            self.storage.put_tx_events(tx_hash, &events)?;
            // And the rejection record (per #442) is also written
            self.storage.put_rejected_tx(tx_hash, RejectedTxRecord { reason: e.to_string(), timestamp: now() })?;
        }
    }
}
```

The new method `transition_from_public_transaction_with_events` is `transition_from_public_transaction` with the additional `events: Vec<DecodedEvent>` return. The old method remains for backward compatibility (delegates to the new one and discards events).

## Genesis and bootstrap

`testnet_initial_state` programs (faucet, etc.) are pre-loaded at genesis. Their execution at genesis time follows the same path: events are stored under the genesis transaction's hash. The decoder gracefully handles a NoStream for pre-events compiled binaries (faucet etc.), so this is zero-config.

## Indexer integration

The existing `indexer_service` (its own service) consumes block events. We add a single hook:

```rust
// indexer/service/src/lib.rs

for tx in block.transactions {
    let events = sequencer_client.get_transaction_events(tx.hash()).await?;
    // existing indexing for receipts, accounts, etc.
    self.index_events(tx.hash(), events).await?;
}
```

The `index_events` method on the indexer is the minimal "reference indexer" required by the prize. See [08_REFERENCE_INDEXER.md](08_REFERENCE_INDEXER.md) for the design.

## Migration story

For an existing program author, adoption requires:

1. Add `nssa_events = { path = "../../nssa_events" }` to their program's `Cargo.toml`
2. Add `nssa_events::install_panic_hook()` at the start of `main`
3. Optionally `#[derive(Event)]` on a struct + `emit_event!(...)` calls
4. Recompile and redeploy the program

No host-side code changes needed for the program. The sequencer just starts seeing events in the journal.

For the sequencer / indexer / wallet operators, adoption requires:

1. Pull the latest sequencer binary that contains the journal decoder
2. Restart the sequencer (events get backfilled on demand from journals; events for already-finalized blocks before the upgrade are unavailable, which is expected)
3. Upgrade indexer to consume the new RPC if they want event-based indexing

## CI considerations

The new `nssa_events` crate joins the existing CI matrix. We add:

- Lint job for `nssa_events` (matches existing clippy.toml + rustfmt.toml)
- Test job for `nssa_events/tests/*` (no RISC0_DEV_MODE needed; pure unit tests of encode/decode)
- One integration job in `integration_tests/` that exercises the end-to-end flow with `RISC0_DEV_MODE=0` (slow, ~5 min) — this is the demo-script test
- Cycle bench update to include `emit_event` cost

CI must stay green on default branch — the prize spec is explicit about this. We tag the demo job as `required` in branch protection.

## Migrated demo program

For the prize submission, we provide one program (`programs/events_demo/`) that exercises:

- A normal success path that emits 3 different events and completes
- A failure path that emits an event then panics
- A budget-exceeded path that emits events in a loop
- A no-event success path (control)

This program is what the demo script runs against. It's standalone (doesn't disturb existing tokens/AMM/etc.) and is small enough to be obviously correct.
