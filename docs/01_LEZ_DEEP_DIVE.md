# 01 · LEZ Deep Dive

Everything we need to know about Logos Execution Zone to build a winning event system. Sourced from a direct read of [`logos-blockchain/logos-execution-zone`](https://github.com/logos-blockchain/logos-execution-zone) at `main` on 2026-05-23.

## The 30-second model

LEZ is a Rust + RISC0 zkVM blockchain with a unique twist: **the same program binary runs in two modes**.

- **Public mode** — executed on-chain by validators directly (no proof). Just RISC-V execution.
- **Private mode** — executed locally by the user, who generates a RISC0 ZK proof; validators only verify the proof.

Both modes use the same compiled ELF. Programs are stateless; all data lives in `Account`s passed explicitly to each invocation.

## Workspace layout (key crates)

| Path | Purpose |
|---|---|
| `nssa/core` | Guest-side runtime. `no_std`-compatible. Defines `ProgramInput`, `ProgramOutput`, `read_nssa_inputs`. **This is our primary target.** |
| `nssa` | Host-side. Wraps `Program::execute` which runs ELF via `risc0_zkvm::default_executor`. **Secondary target — parses the journal.** |
| `program_methods` | Workspace that builds guest ELFs. Re-exports `*_ELF` and `*_ID` constants for use by the sequencer. |
| `programs/*` | Each program (token, vault, amm, faucet, …) is its own crate with a guest `main.rs` in `program_methods/guest/src/bin`. |
| `sequencer/core` | `SequencerCore`: state, block builder, public-execution path. **Tertiary target — wires events into receipts.** |
| `sequencer/service` | jsonrpsee JSON-RPC server. Houses `RpcServer` trait. **Where we add `get_transaction_events`.** |
| `indexer/` | Existing indexer service. We add a minimal example showing how to consume events. |
| `integration_tests/` | End-to-end tests against a real sequencer in standalone mode. Pattern we replicate. |

## The current program model

Every existing program (look at `program_methods/guest/src/bin/token.rs`) follows this exact shape:

```rust
use nssa_core::program::{ProgramInput, ProgramOutput, read_nssa_inputs};
use token_program::core::Instruction;

fn main() {
    let (
        ProgramInput {
            self_program_id,
            caller_program_id,
            pre_states,
            instruction,
        },
        instruction_words,
    ) = read_nssa_inputs::<Instruction>();

    let post_states = match instruction {
        Instruction::Transfer { amount_to_transfer } => {
            let [sender, recipient] = pre_states.try_into().unwrap();
            token_program::transfer::transfer(sender, recipient, amount_to_transfer)
        }
        // …other instructions…
    };

    ProgramOutput::new(
        self_program_id,
        caller_program_id,
        instruction_words,
        pre_states_clone,
        post_states,
    )
    .write();
}
```

The single journal touch point is `ProgramOutput::write()`, which simply calls `env::commit(&self)`. That's it. **One commit per execution, encoding the full output struct.**

## Why this matters for events

Two facts about RISC0 we must internalize:

1. **`env::commit_slice` is incremental.** Each call appends bytes to the journal. The journal is a growing `Vec<u8>` accessible from the host as `session_info.journal.bytes`.

2. **A panic in the guest sets `ExitCode::Halted(non-zero)` and the journal up to that point is preserved.** This is the central enabling fact of our entire design.

So the strategy writes itself:

- Before a program panics, we have the chance to `env::commit_slice(&event_bytes)` for each event
- After the program would normally `ProgramOutput::write()`, those event frames sit *before* the `ProgramOutput` in the journal
- A simple host-side parser scans the journal looking for our magic prefix, yields events, then leaves the cursor at the start of the `ProgramOutput` (if any)
- On panic, the parser yields all events that landed; the absence of a trailing success marker tells the caller "panicked"

## The host-side execution path

From `nssa/src/program.rs:67-87`:

```rust
pub(crate) fn execute(
    &self,
    caller_program_id: Option<ProgramId>,
    pre_states: &[AccountWithMetadata],
    instruction_data: &InstructionData,
) -> Result<ProgramOutput, NssaError> {
    let mut env_builder = ExecutorEnv::builder();
    env_builder.session_limit(Some(MAX_NUM_CYCLES_PUBLIC_EXECUTION));
    Self::write_inputs(/* … */)?;
    let env = env_builder.build().unwrap();

    let executor = default_executor();
    let session_info = executor
        .execute(env, self.elf())
        .map_err(|e| NssaError::ProgramExecutionFailed(e.to_string()))?;  // ← journal discarded on error

    let program_output = session_info
        .journal
        .decode()
        .map_err(|e| NssaError::ProgramExecutionFailed(e.to_string()))?;

    Ok(program_output)
}
```

**The bug we need to address:** when execution panics, `executor.execute()` returns `Err` and the partial journal is lost. Two fixes are possible:

1. **Recover from the executor error.** RISC0 may surface the partial journal even in the error path; if so we extract it.
2. **Catch the panic in the guest.** Install a panic hook that calls `env::commit_slice(&marker)` and `env::halt(1)`. Then `executor.execute()` returns `Ok(SessionInfo { exit_code: Halted(1), journal, .. })` instead of `Err`.

Option 2 is the robust path because it puts the contract under our control. See [04_FAILURE_SEMANTICS.md](04_FAILURE_SEMANTICS.md) for the full analysis.

## The sequencer's role

`sequencer/core/src/lib.rs::build_block_from_mempool` loops over mempool transactions, calling `transition_from_public_transaction` for each. Inside that path, public execution calls `Program::execute` and currently discards the partial journal on error.

Issue [#379](https://github.com/logos-blockchain/logos-execution-zone/issues/379) explicitly identifies this: *"Failed transactions are logged with `error!()` and discarded — the TODO comment even says 'Probably need to handle unsuccessful transaction execution?'"*

Issue [#442](https://github.com/logos-blockchain/logos-execution-zone/issues/442) (open λPrize, builder `paschal533`) is adding `TxReceipt`/`TxStatus`/`RejectedTxRecord` types to `common/src/receipt.rs` and persisting them to RocksDB. **This is where our events plug in.** We extend `TxReceipt` with an optional `events: Vec<DecodedEvent>` field, and the sequencer fills it from the journal whether execution succeeded or panicked.

## The RPC surface

From `sequencer/service/src/service.rs`:

```rust
#[async_trait]
impl<BC> sequencer_service_rpc::RpcServer for SequencerService<BC> {
    async fn send_transaction(&self, tx: NSSATransaction) -> Result<HashType, ErrorObjectOwned>;
    async fn check_health(&self) -> Result<(), ErrorObjectOwned>;
    async fn get_block(&self, block_id: BlockId) -> Result<Option<Block>, ErrorObjectOwned>;
    async fn get_block_range(&self, ..) -> Result<Vec<Block>, ErrorObjectOwned>;
    async fn get_last_block_id(&self) -> Result<BlockId, ErrorObjectOwned>;
    // …more block/account methods…
}
```

We add: `async fn get_transaction_events(&self, tx_hash: HashType) -> Result<Vec<DecodedEvent>, ErrorObjectOwned>;`

If PR-B (#442) has merged by the time we ship, we instead extend `get_transaction_receipt` to include the events field. If not, we add a standalone method and a TODO note in our README pointing to the merge path.

## The privacy circuit angle

The `privacy_preserving_circuit` (in `program_methods/guest/src/bin/privacy_preserving_circuit/`) is the guest that handles private execution. It currently commits a `PrivacyPreservingCircuitOutput` struct (see `nssa/core/src/circuit_io.rs`). For events to work in private execution, we must:

1. Reserve a slot in the privacy circuit's journal for the event byte-stream
2. Decide which event types are safe to emit in private mode (no PII leakage)

The simple answer: **events emitted in private execution are committed as opaque bytes inside the proof, and only the program author decides what fields to include**. Our SDK exposes a `#[event(private_safe = true)]` attribute that programs use to mark events publishable in private mode. Unmarked events emit a fixed "PrivateEventOccurred" placeholder so observers see *that* something happened without seeing what.

See [08_PRIVACY_CONSIDERATIONS section in 03_EVENT_SYSTEM_DESIGN.md](03_EVENT_SYSTEM_DESIGN.md#privacy-considerations) for the full design.

## Things we don't need to touch

- `mempool` — transaction queuing is upstream of execution
- `bedrock` — Logos blockchain node bindings, the chain-side
- `wallet*` — client-side wallets
- `keycard*` — hardware key support
- `explorer_service` — Leptos UI, out of scope per prize spec
- `key_protocol` — cryptography primitives

Touching these is overreach and slows submission. Stay surgical.

## Tools we will reuse

- `tools/cycle_bench` — already exists for CU measurement, we add a target for `emit_event` cost
- `Justfile` — gives us `just run-sequencer` and `just run-bedrock` for local testing
- `integration_tests/configs/debug/` — the standalone sequencer config we run our demo against
