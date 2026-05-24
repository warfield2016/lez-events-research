# 06 · Rust SDK API

The Rust-facing API that LEZ program authors use. Doubles as the spec section "Usability" in the prize's success criteria.

## Crate layout

```
nssa_events/                    # workspace crate
├── Cargo.toml
├── src/
│   ├── lib.rs                  # public surface
│   ├── event.rs                # Event trait
│   ├── emit.rs                 # emit_event! macro + __emit_internal
│   ├── buffer.rs               # thread-local byte counter, flush logic
│   ├── panic.rs                # install_panic_hook
│   ├── encoder.rs              # frame encoding (guest-side, no_std)
│   └── decoder.rs              # frame decoding (host-side, std-only, feature = "host")
├── derive/
│   ├── Cargo.toml              # proc-macro = true
│   └── src/lib.rs              # #[derive(Event)] implementation
└── tests/
    ├── wire_format_vectors.rs  # spec test vectors
    ├── roundtrip.rs            # encode → decode round trips
    └── budget.rs               # 16 KiB budget enforcement
```

Two crates because procedural macros need their own crate by Rust's rules. The derive crate is re-exported from `nssa_events` so users only `use nssa_events::Event;`.

## The Event trait

```rust
pub trait Event: borsh::BorshSerialize {
    const DISCRIMINANT: [u8; 8];
    const PRIVATE_SAFE: bool = false;
    const QUALIFIED_NAME: &'static str;

    fn to_payload(&self) -> Vec<u8> {
        borsh::to_vec(self).expect("borsh serialization of an Event must not fail")
    }
}
```

Three associated constants:

- `DISCRIMINANT` — the 8-byte BLAKE3-derived ID
- `PRIVATE_SAFE` — set by `#[event(private_safe)]`; defaults to false
- `QUALIFIED_NAME` — the human-readable type path, used by the decoder CLI for rendering

The single method `to_payload` has a default that uses borsh. Authors can override it for custom encoding (rare; we don't recommend).

## The derive macro

```rust
#[derive(nssa_events::Event, borsh::BorshSerialize)]
pub struct InsufficientFunds {
    pub account: nssa_core::account::AccountId,
    pub requested: u128,
    pub available: u128,
}
```

Expands to (roughly):

```rust
impl nssa_events::Event for InsufficientFunds {
    const QUALIFIED_NAME: &'static str = concat!(
        module_path!(),
        "::",
        "InsufficientFunds"
    );

    const DISCRIMINANT: [u8; 8] = {
        let bytes = blake3::hash_const(
            const_concat_bytes!(b"lez-event:", Self::QUALIFIED_NAME.as_bytes())
        );
        let mut d = [0u8; 8];
        d.copy_from_slice(&bytes.as_bytes()[..8]);
        d
    };
}
```

Two non-obvious implementation choices:

1. **`module_path!()` is evaluated at the derive call site.** This gives us the fully-qualified path correctly. If the type is re-exported, the discriminant tracks the original definition site — which is what we want for stability.

2. **`blake3::hash_const`** requires the input length to be known at compile time. We use the `const-blake3` crate (or hand-roll if it's not stable for our toolchain). If `const` BLAKE3 turns out to be problematic, fall back to: compute the discriminant at runtime once via `LazyLock`. The trade-off is a one-time cost per program — negligible.

The attribute parsing:

```rust
#[derive(nssa_events::Event, borsh::BorshSerialize)]
#[event(private_safe)]   // sets PRIVATE_SAFE = true
pub struct PublicTransferCompleted { /* … */ }
```

For v1 the only supported attribute is `private_safe`. Future versions may add `#[event(rename = "...")]` for custom qualified names, but we resist this for v1 — names should track Rust paths.

## The emit_event! macro

```rust
#[macro_export]
macro_rules! emit_event {
    ($event:expr) => {{
        $crate::__emit_internal(&$event, $crate::self_program_id());
    }};
    ($event:expr, $program_id:expr) => {{
        $crate::__emit_internal(&$event, $program_id);
    }};
}
```

Two forms:

- `emit_event!(MyEvent { … })` — uses the program's own ID (read once at startup)
- `emit_event!(MyEvent { … }, OTHER_ID)` — for advanced cases where a program emits events on behalf of another (rare; not used in v1 demos)

The single-arg form requires `self_program_id()` to be available. We expose it as a `pub fn self_program_id() -> ProgramId` that returns a `OnceCell`-cached value, populated by `read_nssa_inputs()` (which already reads it from the env).

Implementation of `__emit_internal`:

```rust
#[doc(hidden)]
pub fn __emit_internal<E: Event>(event: &E, program_id: ProgramId) {
    let payload = event.to_payload();
    let frame_len = 40 + payload.len();

    // Budget check
    let new_total = BYTES_WRITTEN.get() + 2 + frame_len;
    if new_total > BUDGET_BYTES {
        commit_budget_exceeded_trailer();
        env::halt(2);
    }

    // Header (committed lazily on first event)
    ensure_header_committed();

    // Frame
    let mut frame_bytes = Vec::with_capacity(2 + frame_len);
    frame_bytes.extend_from_slice(&(frame_len as u16).to_le_bytes());
    frame_bytes.extend_from_slice(&E::DISCRIMINANT);
    frame_bytes.extend_from_slice(bytemuck::cast_slice(&program_id));  // ProgramId is [u32; 8]
    frame_bytes.extend_from_slice(&payload);

    env::commit_slice(&frame_bytes);
    BYTES_WRITTEN.set(new_total);
}
```

A subtle choice: **lazy header commit**. We don't commit the 12-byte header until the first event is emitted. This avoids polluting the journal of programs that import `nssa_events` but never call `emit_event!`. For programs that emit nothing, the journal is identical to the pre-events behavior.

Another subtle choice: **eager per-event commit**. We do NOT buffer events in memory. Each `emit_event!` triggers an `env::commit_slice` call immediately. Why:

- No flush-on-panic logic needed — events that landed are already in the journal
- Memory overhead is fixed (one `Vec<u8>` of frame_len for marshaling, freed immediately)
- The panic-hook code stays trivial (just commits the trailer)

The trade-off is one `env::commit_slice` call per event vs one call per N events. RISC0's commit_slice has modest overhead (~50-100 cycles per call); for typical event volumes (<10 per tx) this is negligible.

## The main! wrapper (optional convenience)

For programs that want zero-boilerplate adoption:

```rust
nssa_events::main!(MyInstruction, |input: ProgramInput<MyInstruction>, instruction_words| {
    // user code returns ProgramOutput
    // panic hook auto-installed, success trailer auto-written on return
});
```

Expands to:

```rust
fn main() {
    nssa_events::install_panic_hook();

    let (input, instruction_words) = nssa_core::program::read_nssa_inputs::<MyInstruction>();

    let output: nssa_core::program::ProgramOutput = (|input, instruction_words| {
        // user closure
    })(input, instruction_words);

    nssa_events::commit_success_trailer();
    output.write();
}
```

This is the easy-mode API for new programs. Existing programs can migrate incrementally:

```rust
// Stage 1: Just add the panic hook + a few events
fn main() {
    nssa_events::install_panic_hook();

    let (input, instr) = read_nssa_inputs::<MyInstruction>();
    if !valid(&input) {
        emit_event!(ValidationFailed { reason: "..." });
        panic!("invalid");
    }

    let output = process(input, instr);
    nssa_events::commit_success_trailer();  // <-- explicit; required before ProgramOutput::write
    output.write();
}
```

The trailer-commit is the one thing users must remember. We considered making `ProgramOutput::write()` automatically commit the success trailer, but that's a host-side dependency change and we want this SDK to be additive only.

## The decoder API (host-side)

```rust
#[cfg(feature = "host")]
pub mod decoder {
    use nssa_core::program::ProgramId;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct DecodedEvent {
        pub program_id: ProgramId,
        pub discriminant: [u8; 8],
        pub payload: Vec<u8>,
    }

    #[derive(Debug)]
    pub enum DecodedStream {
        Success { events: Vec<DecodedEvent>, output_offset: usize },
        Panicked { events: Vec<DecodedEvent> },
        BudgetExceeded { events: Vec<DecodedEvent> },
        ExplicitNoStateChange { events: Vec<DecodedEvent> },
        NoStream,
        Invalid { reason: InvalidReason, events_so_far: Vec<DecodedEvent> },
    }

    pub fn decode(journal: &[u8]) -> DecodedStream { /* … */ }
}
```

Two key API choices:

1. **`Invalid` returns `events_so_far`.** Even when a stream is malformed, we surface what we parsed up to the invalid frame. This is debugging-friendly.

2. **Typed deserialization is the caller's job.** The decoder yields raw payload bytes; the caller knows the discriminant and matches it against a registry of known types they care about. We provide a `DiscriminantRegistry<T>` helper:

```rust
let registry = DiscriminantRegistry::new()
    .register::<InsufficientFunds>()
    .register::<TransferCompleted>()
    .register::<AccountFrozen>();

let typed_events = registry.decode_all(&decoded_stream.events());
// typed_events is Vec<TypedEvent<MyAppEvents>>
// where TypedEvent::Known(MyAppEvents) or TypedEvent::Unknown(DecodedEvent)
```

The registry pattern keeps the decoder dependency-free for callers that just want raw frames, while giving typed-event consumers ergonomic ADT-based dispatch.

## The CLI decoder

The submission ships `tools/events_cli/` with a binary `nssa-events`:

```bash
$ nssa-events decode --hash 0xabc123... --rpc http://localhost:8080
[12:34:56.789] InsufficientFunds (program: 0x...)
    account:   Public/4X9kAcnCZ1Ukkbm3nywW9xfCNPK8XaMWCk3zfs1sP4J7
    requested: 1000
    available: 500

[12:34:56.790] [trailer] Panicked

$ nssa-events decode --hash 0xabc123... --format json --rpc http://localhost:8080
{
  "tx_hash": "0xabc123...",
  "outcome": "Panicked",
  "events": [
    {
      "discriminant": "0x9a8b7c6d5e4f3a2b",
      "type": "token_program::events::InsufficientFunds",
      "program_id": "0x...",
      "payload": {
        "account": "Public/4X9kAcnCZ1Ukkbm3nywW9xfCNPK8XaMWCk3zfs1sP4J7",
        "requested": 1000,
        "available": 500
      }
    }
  ]
}
```

The CLI:

- Connects to a sequencer via the standard jsonrpsee client
- Calls `get_transaction_events(hash)` (or `get_transaction_receipt(hash)` once #442 merges)
- Decodes against a built-in registry of event types from the workspace's known programs
- Renders as text (default) or JSON
- Supports `--format=hex` for raw byte inspection

A nice touch for the demo: `nssa-events tail` opens a polling subscription that prints events as new blocks come in.

## Documentation in the SDK

Every public item in `nssa_events` has rustdoc with:

- Purpose
- Example usage
- Forward-compatibility notes
- Cross-references to the wire format spec

`cargo doc --no-deps -p nssa_events` produces complete documentation. The README of the crate includes a quickstart for adding events to an existing program.

## Stability promises

- The wire format is stable for v1 (this submission).
- The Rust API may evolve: deprecated items will be marked, removed in next major.
- The `Event` trait's three constants are part of the wire format; they're stable.
- The `derive(Event)` macro behavior is stable.
- The CLI's `decode` subcommand output is stable for tooling consumption.

## Non-goals (deliberate)

- No async API. Programs run synchronously inside RISC0.
- No global registry. Each program publishes its own.
- No event filters or transforms. Indexers do that.
- No subscriptions. Polling-only for v1.
- No metadata generation. Programs export their own event types crate.
