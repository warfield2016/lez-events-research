# 03 · Event System Design

The complete architectural design. Read [01_LEZ_DEEP_DIVE](01_LEZ_DEEP_DIVE.md) and [02_PRIOR_ART](02_PRIOR_ART.md) first; this doc assumes you know the constraints.

> **Ecosystem note (added 2026-05-24):** This doc reasons about events as a LEZ-internal feature. After reviewing [build.logos.co](https://build.logos.co/) — which explicitly frames Logos as a three-layer stack (Blockchain + Storage + Messaging) accessed via Logos Core, a plugin-based runtime — this framing is too narrow. See [16_ECOSYSTEM_FIT.md](16_ECOSYSTEM_FIT.md) for the improved cross-layer architecture. The design below is correct for the LEZ-internal v1 problem but should be evolved if you're building events for the modern stack.

## Design decisions, locked

| Decision | Choice | Alternative considered | Why we chose this |
|---|---|---|---|
| Where events live | Inside the RISC0 journal, prefixed | Side-channel via host imports | Journal is the only channel attestable by the proof; private execution requires this |
| Encoding | Borsh payload, fixed-header frame | Postcard / SCALE / custom TLV | Borsh is already the project convention (`common/src/receipt.rs` in #442 uses borsh+serde) |
| Discriminant | `BLAKE3(qualified_type_name)[..8]` | Sequential u32, type registry | Reproducible from source, no central registry needed, collision-safe |
| Panic survival | Panic hook + `env::halt(1)` | Try-to-recover from executor error | Puts contract under our control; doesn't depend on undocumented RISC0 behavior |
| Size limit | 16 KiB per tx; budget-exceeded marker | Soft truncation; no limit | Deterministic + recoverable; prevents griefing |
| Ordering | Emission order = wire order | Per-program grouping | Programs are stateless and single-threaded inside zkVM; emission order is meaningful |
| Privacy | Per-event `private_safe` attribute | All-or-nothing in private mode | Programmer choice; matches LEZ's design philosophy of explicit privacy |
| API style | Macro: `emit_event!(T)` | Function: `emit_event(t)` | Macro can capture source location for debug builds |
| Schema discovery | Published Rust crate per program | Hosted registry | No infrastructure dependency; works offline; the existing `program_methods` workspace is already this pattern |

## The wire format in one diagram

```
       0                1                2                3
       ┌────────────────────────────────────────────────────┐
   0   │  'L'  'E'  'Z'  'E'        (magic, 4 bytes)        │
       ├────────────────┬───────────────────────────────────┤
   4   │ ver=1 │ flags  │     reserved                       │  ver/flags/reserved (4 bytes)
       ├───────┴────────┴───────────────────────────────────┤
   8   │  frame_count_lower_bound (u32 LE, 0 = unknown)     │  hint for parsers; not authoritative
       ├────────────────────────────────────────────────────┤
  12   │  Frame 1                                            │
       │  ┌──────────────────────────────────────────────┐  │
       │  │ frame_len (u16 LE, excludes this field)      │  │
       │  ├──────────────────────────────────────────────┤  │
       │  │ discriminant (8 bytes)                       │  │
       │  ├──────────────────────────────────────────────┤  │
       │  │ program_id ([u32; 8] = 32 bytes)             │  │
       │  ├──────────────────────────────────────────────┤  │
       │  │ payload (borsh-encoded fields, var length)   │  │
       │  └──────────────────────────────────────────────┘  │
       ├────────────────────────────────────────────────────┤
       │  Frame 2 …                                          │
       ├────────────────────────────────────────────────────┤
       │  Trailer (1 byte): 0=success | 1=panic | 2=budget   │
       └────────────────────────────────────────────────────┘
       │  [Followed by the existing ProgramOutput bytes,     │
       │   committed by ProgramOutput::write() as usual]     │
       └────────────────────────────────────────────────────┘
```

Why a **u16 frame length**: 65 KiB ceiling per frame is plenty for any realistic event, and a u16 saves 2 bytes per frame vs u32. Combined with the 16 KiB per-tx budget, individual frames are typically <512 bytes.

Why **trailer at the end** rather than a header field: we don't know in advance how many events will be emitted. Trailer is the last thing committed before `ProgramOutput::write()` runs; if execution panics first, the trailer is missing — that absence is the "panic" signal. The panic hook explicitly writes `0x01` then halts.

## The host-side decoder, in pseudocode

```rust
pub struct DecodedEvent {
    pub program_id: ProgramId,
    pub discriminant: [u8; 8],
    pub payload: Vec<u8>,
}

pub enum DecodedStream {
    Success { events: Vec<DecodedEvent>, output_offset: usize },
    Panicked { events: Vec<DecodedEvent> },
    BudgetExceeded { events: Vec<DecodedEvent> },
    NoStream,  // No magic prefix found — pre-event-system program
}

pub fn decode(journal: &[u8]) -> DecodedStream {
    // 1. Locate the magic prefix. For now, assume offset 0.
    if !journal.starts_with(b"LEZE") { return DecodedStream::NoStream; }

    // 2. Walk frames.
    let mut cursor = 12;  // skip magic + ver/flags + frame_count_hint
    let mut events = Vec::new();
    loop {
        if cursor >= journal.len() { return DecodedStream::Panicked { events }; }

        // Check if this is the trailer byte
        if matches!(journal[cursor], 0x00 | 0x01 | 0x02) && /* next byte is start-of-ProgramOutput or EOF */ {
            return match journal[cursor] {
                0x00 => DecodedStream::Success { events, output_offset: cursor + 1 },
                0x01 => DecodedStream::Panicked { events },
                0x02 => DecodedStream::BudgetExceeded { events },
                _ => unreachable!(),
            };
        }

        // Otherwise it's a frame.
        let frame_len = u16::from_le_bytes([journal[cursor], journal[cursor+1]]) as usize;
        let frame_end = cursor + 2 + frame_len;
        let frame = &journal[cursor+2..frame_end];
        events.push(parse_frame(frame));
        cursor = frame_end;
    }
}
```

A subtlety: distinguishing "trailer byte" from "start of a frame_len that happens to start with 0x00/0x01/0x02" requires that a `frame_len` of 0..2 is reserved (frames are always ≥ 40 bytes because of the discriminant+program_id fields). So we treat any byte ≤ 0x02 at a frame boundary as the trailer.

A cleaner alternative: **explicit trailer prefix**. We use byte `0xFF 0x00`/`0xFF 0x01`/`0xFF 0x02` — three bytes total — so the trailer cannot collide with any valid frame_len (which is little-endian, so the high byte is at offset+1). This is the production-recommended choice and is what the spec in [05_WIRE_FORMAT_SPEC](05_WIRE_FORMAT_SPEC.md) standardizes on.

## The guest-side emission API

Three layers of API ergonomics:

### Layer 1: derive macro

```rust
use nssa_events::Event;

#[derive(Event, BorshSerialize)]
pub struct InsufficientFunds {
    pub account: AccountId,
    pub requested: u128,
    pub available: u128,
}
```

The `#[derive(Event)]` macro emits an `impl Event for InsufficientFunds` that:

- Computes `const DISCRIMINANT: [u8; 8] = BLAKE3(concat!(module_path!(), "::", "InsufficientFunds"))[..8];`
- Implements `fn to_payload(&self) -> Vec<u8> { borsh::to_vec(self).unwrap() }`
- Optional attribute `#[event(private_safe = true)]` marks the type as safe to emit in private execution

### Layer 2: macro for emission

```rust
emit_event!(InsufficientFunds { account, requested: amount, available: balance });
```

Expands to:

```rust
nssa_events::__emit_internal(
    &InsufficientFunds { account, requested: amount, available: balance },
    SELF_PROGRAM_ID,
);
```

We use a macro instead of a plain function so we can capture source location in debug builds (`file!()`, `line!()`) for richer panic messages. Release builds optimize the location away.

### Layer 3: panic hook installation

Programs opt in by calling `nssa_events::install_panic_hook()` at the start of `main`. This installs a `std::panic::set_hook` that:

1. Calls `__flush_pending_events()` — no-op if events are already flushed (we flush eagerly)
2. Calls `env::commit_slice(&[0xFF, 0x01])` — the panic trailer
3. Calls `env::log(&panic_info.to_string())` for human-readable debugging
4. Lets the original hook run (which prints the panic) and then RISC0's `__rust_panic` halts execution with non-zero exit code

The cleanest API is a tiny wrapper that does this automatically:

```rust
nssa_events::main!(|input: ProgramInput<MyInstruction>| {
    // Your program logic here. Panic hook is installed.
    // Trailer is written on normal return.
    todo!()
});
```

But we keep the un-wrapped form available so programs can opt in incrementally without rewriting their `fn main`.

## Privacy considerations

LEZ has two execution modes:

- **Public:** validators re-execute the program directly. Journal contents are public anyway because the host reads them on chain.
- **Private:** user runs the program locally and submits only a proof. The journal is committed inside the proof — what gets out is whatever the privacy circuit (`program_methods/guest/src/bin/privacy_preserving_circuit/`) exposes.

For events in private mode, we follow this rule:

- An event marked `#[event(private_safe = true)]` is emitted into the journal byte-for-byte. The privacy circuit MUST be updated to forward our event-stream bytes through to its `PrivacyPreservingCircuitOutput`.
- An event NOT marked private-safe is replaced at emission time with a fixed `RedactedPrivateEvent { discriminant: [u8;8] }` frame. Observers see *that* an event occurred and which type it was, but not the payload.

This rule is the simplest defensible default. It can be tightened by future LP prizes (e.g., zero-knowledge predicate events that prove a property without revealing the value).

In the current LP-0012 implementation we ship:

- The public-execution path fully (all criteria pass)
- A documented hook in the privacy circuit (one PR touching `output.rs` to forward event bytes)
- The redaction rule documented but enforced only by code review for now (the SDK refuses to emit non-private-safe events when a feature flag `nssa_events/private_mode` is enabled)

This keeps scope manageable while honoring the prize's stated "explicit about what's safe to emit" requirement.

## Cross-program calls and event attribution

LEZ supports chained calls (`ChainedCall` in `nssa_core::program`). Up to `MAX_NUMBER_CHAINED_CALLS = 10` calls per transaction. Each callee is a fresh guest execution with its own journal.

Today, chained calls produce sub-`ProgramOutput`s that the executor recursively decodes. For events to flow correctly:

- Each guest's journal carries its own event stream
- The host-side decoder is called per-guest and produces a flat list of events tagged with the `program_id` of the emitter
- The receipt aggregates events across the call tree, preserving order

The `program_id` field in each frame is what enables this attribution. It's redundant for the top-level call (we know the program ID from the transaction), but for chained calls it's the only correct way to know which program emitted which event.

## Size budget rationale

Why 16 KiB per transaction:

- Default RISC0 session limit in LEZ is **32 M cycles** (`MAX_NUM_CYCLES_PUBLIC_EXECUTION` in `nssa/src/program.rs:18`). 16 KiB of events would consume <0.1% of that budget — not a real cost concern.
- 16 KiB is comfortably below RocksDB default block size (32 KiB), so receipts including events still fit in a single block read.
- It's large enough that any realistic program (even a vault liquidation emitting 50 events) fits.
- It's small enough that an attacker can't bloat the chain by emitting megabytes of events. Combined with the per-tx cycle limit, the effective rate-limit is well-bounded.

The budget is enforced inside `emit_event!`: if `current_bytes + new_frame_bytes > 16384`, the macro:

1. Commits the budget-exceeded trailer (`0xFF 0x02`)
2. Calls `env::halt(2)` (halt code 2 = budget exceeded)

The host decoder sees the trailer and surfaces `EventBudgetExceeded`. The transaction's state changes (post-states) are **discarded** — same as a panic — because `ProgramOutput::write()` never ran. This is intentional: a program that runs out of event budget shouldn't be able to commit state changes either, otherwise an attacker could craft an instruction that runs out of budget mid-state-update.

## Determinism guarantees

Three things ensure events are deterministic across host re-executions:

1. **Borsh is deterministic by construction** (no HashMap iteration, no float ambiguity)
2. **Discriminants are content-addressed** via BLAKE3 of the qualified type name
3. **Emission order = wire order** because guest execution is single-threaded (RISC0 is sequential)

So two validators running the same transaction will produce identical journal bytes including identical event frames. The fact that this is true is *also* what makes events safely part of the privacy circuit's proof commitment.

## What we explicitly punt

These are reasonable extensions but out of scope for the prize submission:

- **Indexed event fields.** Cosmos lets you query `attributes.foo = bar`. We do not. An indexer can do that itself by deserializing the payload.
- **Event filters in the RPC.** Eth has `eth_getLogs` with topic filters. We expose `get_transaction_events` only; bulk filtering is the indexer's job.
- **Event types declared in a manifest.** No `events.toml` or generated bindings. Programs publish their event types as Rust crates; consumers depend on those crates.
- **Cross-transaction event streams.** Subscriptions, webhook-style. The reference indexer in [08_REFERENCE_INDEXER.md](08_REFERENCE_INDEXER.md) provides polling; pub/sub is future work.

Each of these is a future λPrize candidate.
