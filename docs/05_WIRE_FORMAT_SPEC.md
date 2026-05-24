# 05 · Wire Format Specification

This is what ships as `docs/event-format.md` in the final submission (one of the explicit submission requirements). Numbered sections for citability.

## 1. Scope and goals

This specification defines the on-the-wire encoding of structured events emitted by LEZ programs during execution. The encoding:

- Is **deterministic**: two valid executions producing the same events produce identical bytes.
- Is **append-only**: events are emitted incrementally; the wire encoding preserves emission order.
- Survives **program failure**: events committed before a panic remain parseable.
- Is **versioned**: future changes are detectable and can be rejected by old decoders.
- Is **forward-compatible**: unknown frame types are skippable without parsing payload.
- Is **schema-discriminated**: the type of an event payload is determined by an 8-byte discriminant, independent of any registry.

## 2. Terminology

- **Journal** — the byte buffer committed by a guest RISC0 program via `env::commit*` calls. Accessed by the host as `risc0_zkvm::SessionInfo::journal::bytes` (a `Vec<u8>`).
- **Stream** — the byte subsequence within the journal that encodes an event sequence per this specification.
- **Frame** — a single event encoded within the stream.
- **Trailer** — the final byte sequence indicating how execution concluded.
- **Discriminant** — an 8-byte identifier derived from a Rust type's fully qualified name.

## 3. Stream structure

A stream is the concatenation:

```
stream := header || frame* || trailer
```

Where:

- `header` is the 12-byte fixed prefix
- `frame*` is zero or more event frames
- `trailer` is exactly 3 bytes indicating outcome

If a stream is detected in a journal (the magic prefix is present at the expected offset), the journal MUST be parsed per this specification. Otherwise the journal is treated as a pre-events legacy program output and decoded by the existing path.

## 4. Header

```
Offset  Length  Field                       Value
0       4       magic                       0x4C 0x45 0x5A 0x45 ("LEZE")
4       1       version                     0x01
5       1       flags                       0x00 (reserved, must be 0 in v1)
6       2       reserved                    0x00 0x00 (must be 0 in v1)
8       4       frame_count_hint            u32 LE, count of frames produced;
                                            0 means "unknown" (panic before count finalized)
                                            this is a parser hint, not authoritative
```

Decoders MUST verify magic == "LEZE" and version == 1. If either fails, the decoder reports `NoStream` and the journal is handled by the legacy path.

The `flags` byte is reserved. v2 will define meanings; v1 decoders reject non-zero flags.

The `frame_count_hint` is committed by the guest immediately before the trailer. Until the program completes (or panics), the value committed in the header is 0. Decoders MUST NOT rely on this hint being non-zero; they MUST count frames by walking. The hint exists so that off-chain indexers reading a known-good stream can pre-allocate vectors.

**Note on frame_count_hint and incremental commits:** because the header is committed at the *start* of execution (before any events), and the count is finalized only at the *end*, the value committed in the header is always 0 for the v1 format. The hint is reserved for a v2 format where the guest could go back and rewrite the header — not currently possible without RISC0 protocol changes. We leave it as a documented-zero field for now and an idiomatic place for v2 evolution.

## 5. Frame structure

```
Offset  Length  Field           Value
0       2       frame_len       u16 LE, length of bytes following this field (excludes itself)
2       8       discriminant    type discriminant (see §6)
10      32      program_id      [u32; 8] LE = 32 bytes, the emitting program's ID
42      var     payload         borsh-encoded fields
```

`frame_len` MUST equal 40 + len(payload). Decoders MUST validate. A frame_len < 40 is invalid; decoders treat as a corrupt stream and return `InvalidStream`.

`frame_len` is u16, so payload is capped at 65495 bytes (65535 - 40). Combined with the 16 KiB per-tx budget (§9), a single frame will typically be far smaller.

## 6. Discriminant derivation

For a Rust event type `T`:

```
discriminant(T) = BLAKE3(b"lez-event:" || qualified_name(T))[0..8]
```

Where `qualified_name(T)` is the type's fully-qualified path including the originating crate name and module path, with `::` as separator. Example: `qualified_name(InsufficientFunds)` in a crate `token_program` module `events` is `"token_program::events::InsufficientFunds"`.

The literal prefix `b"lez-event:"` (10 bytes) is a domain separator so discriminants cannot collide with any other BLAKE3-derived identifier used by LEZ.

Rationale:

- BLAKE3 has 256-bit output; truncating to 64 bits gives a 2^-32 collision probability per pair, sufficient for the realistic event-type space (typically < 1000 per program).
- The prefix prevents accidental cross-domain collisions.
- Anchoring to the qualified Rust name means re-deriving the discriminant from source code is trivial — no registry, no shared state.

The `#[derive(Event)]` macro emits `pub const DISCRIMINANT: [u8; 8] = …;` for each event type. The discriminant is computed at compile time via a `const fn` using a `const`-compatible BLAKE3 implementation (`blake3` crate v1.5+ supports `const` hashing for known-length inputs).

## 7. Payload encoding

Payload is `borsh::to_vec(event)`. Borsh is:

- Used elsewhere in the LEZ workspace (`common/src/receipt.rs` in the receipts PR)
- Deterministic (no HashMap iteration, no float ambiguity)
- Compact (smaller than JSON/Protobuf for typical struct sizes)
- Already supported by the workspace's Cargo dependencies

Decoders deserialize payloads against the appropriate Rust type using `borsh::from_slice`. The type is identified by matching the frame's discriminant against a registry the decoder consumer maintains.

For un-recognized discriminants, the decoder yields an `UnknownEvent` frame with the discriminant + raw payload bytes. This supports forward compatibility.

## 8. Trailer

```
Offset  Length  Field      Value
0       1       trailer_id 0xFF
1       1       outcome    0x00 = Success
                           0x01 = Panic
                           0x02 = BudgetExceeded
                           0x03 = ExplicitNoStateChange
                           0x04..=0xFF = reserved for future outcomes
2       1       reserved   0x00
```

The trailer is always exactly 3 bytes. Decoders MUST treat any byte sequence at a frame boundary beginning with `0xFF` as a trailer attempt. The first byte after `0xFF` determines outcome.

Decoders reject trailer outcomes ≥ 0x04 in v1 by yielding a "reserved trailer" error. Future versions of this spec MAY define semantics for higher outcome codes.

**Why 0xFF as trailer sentinel:** frame_len is u16 LE. A frame starting at the trailer position would have frame_len.lo at that byte. For a valid frame, frame_len >= 40, so the low byte is at least 0x28. The byte 0xFF as frame_len.lo would imply a frame length >= 0xFF or with high byte ≥ 1 (i.e., ≥ 256), which is valid in principle. So distinguishing trailer from frame purely on byte-prefix is unsafe.

To make it safe: after a successful frame parse, the decoder checks the **next two bytes**. If they are `0xFF` followed by a valid outcome byte (0x00..=0x03), it is a trailer. If the trailer byte is followed by anything else, the decoder treats the entire `0xFF ?? ??` as the start of a new frame — frame_len = `??` in u16 LE — and attempts to parse. If this fails (frame goes past journal end), the decoder reports `InvalidStream`.

This is a deterministic disambiguation rule. Programs SHOULD NOT emit events whose total stream-cursor position causes the next 2 bytes to be `0xFF 0x00..0x03`. In practice this is automatic — frames don't end with arbitrary alignment because each one is offset by its own frame_len.

A simpler alternative we evaluated: a **stuffing rule** where any 0xFF byte inside a payload is escaped to 0xFF 0xFF. This makes the trailer trivially unambiguous but adds runtime cost. We rejected it on grounds of complexity. The deterministic-disambiguation rule above is sufficient and zero-cost.

## 9. Budget enforcement

Each guest program tracks the cumulative bytes committed to the event stream in a thread-local `EVENT_BYTES_WRITTEN: Cell<usize>`. Before committing a frame of length L:

```
if EVENT_BYTES_WRITTEN + 2 + L > 16384 {
    env::commit_slice(&[0xFF, 0x02, 0x00]);  // BudgetExceeded trailer
    env::halt(2);
}
```

The 16384-byte budget includes the 12-byte header and 3-byte trailer (effective payload+frame_overhead budget is 16369 bytes).

The budget is fixed at the SDK level for v1. v2 may make it configurable per-program via a build-time constant. This is intentional — a global budget gives indexers a stable upper bound on receipt size.

## 10. Ordering

Frames appear in the stream in the order `emit_event!` was called within the guest's execution. Because RISC0 execution is single-threaded, this is the program's source-code order modulo control flow.

Decoders MUST preserve order; indexers MUST present events in source-emission order. For chained calls (where a program invokes another program), each callee produces its own stream; the host concatenates them in call order. Within a single program's stream, ordering is preserved by construction.

## 11. Versioning policy

- v1 (this document) is committed with `version = 0x01` and `flags = 0x00`.
- A v2 introducing breaking changes will use `version = 0x02`. v1 decoders MUST reject.
- Non-breaking additions (e.g., new outcome codes, new flag bits) are allowed in v1 via the reserved fields. Old decoders MUST handle gracefully:
  - Unknown outcomes are reported as `UnknownOutcome(code)`.
  - Unknown flag bits are ignored (a flag is per-stream metadata, not per-frame).

## 12. Test vectors

The submission ships `tests/wire_format_vectors.rs` with:

- An empty event stream with success trailer (15 bytes total: 12 header + 3 trailer)
- A single small event stream (12 header + 1 frame of 42 bytes + 3 trailer = 57 bytes)
- A multi-event stream with three events of varying sizes
- A panic trailer following two events
- A budget-exceeded trailer
- An invalid stream (frame_len < 40)
- A version-mismatch stream (version = 0x02)
- A no-stream journal (no magic prefix)

Vector files are hex-encoded so they can be diffed.

## 13. Schema discovery

Programs publish their event types as a Rust crate (e.g., `token_program_events` published next to `token_program_core`). Indexers depend on these crates at their own discretion. The discriminant in each frame plus the published types give the indexer everything needed.

A program author may choose to NOT publish their event types — in that case indexers see `UnknownEvent` frames with raw bytes and must reverse-engineer the schema. The wire format remains decodable regardless.

## 14. Privacy mode

When emitting an event marked NOT `private_safe` inside a private-execution context, the SDK substitutes the user's event with a fixed `RedactedPrivateEvent` frame:

```
discriminant = BLAKE3("lez-event:nssa_events::RedactedPrivateEvent")[..8]
program_id   = self_program_id
payload      = borsh::to_vec(&RedactedPrivateEvent { original_discriminant: original.discriminant })
```

This preserves the count and order of events while hiding payloads. Indexers see the metadata; users see nothing private.

## 15. Reference implementation pointers

The reference encoder lives in `nssa_events/src/encoder.rs` (guest-side, no_std).
The reference decoder lives in `nssa_events/src/decoder.rs` (host-side, std).
Type vectors are in `nssa_events/tests/wire_format_vectors.rs`.

A standalone CLI decoder (`nssa-events-cli`) lives in `tools/events_cli/` and is the human-friendly renderer required by the prize's "human-friendly rendering" criterion.
