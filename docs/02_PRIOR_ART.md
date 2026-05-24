# 02 · Prior Art Survey

How other ecosystems solved structured event emission. The prize explicitly cites Solana and Cosmos SDK — we go deeper, because evaluators will spot a submission that cribs from one example and ignores the trade-offs.

## TL;DR: the design space

| System | Format | Indexed? | Survives fail? | Schema | Per-event cost |
|---|---|---|---|---|---|
| Solana `logMessages` | text strings | no | yes (in `meta`) | none | ~100 CU |
| Solana Anchor events | borsh + b64 in log | by sentinel | yes | discriminator | ~1000 CU |
| Ethereum `LOG0…LOG4` | hashed topics + data | yes (4 topics) | **no** (state reverts) | ABI off-chain | 375 + 8/byte |
| Cosmos SDK events | `(type, [(key, value)])` | yes (key=value) | partial | none | n/a |
| NEAR event logs | JSON in `EVENT_JSON:` log line | no | yes (in receipts) | NEP-297 strings | n/a |
| Substrate / Polkadot | typed via runtime metadata | yes | no (extrinsic-level) | full metadata | weight-based |

Each one made different trade-offs. Our design is closest to **Anchor's discriminator-prefix-borsh pattern** combined with **Cosmos's first-class-RPC retrievability** and **Solana's panic-survival semantics**. Below is what we steal from each, and what we deliberately don't.

## Solana `logMessages` — the panic-survival precedent

Solana stores log messages in `TransactionMeta.logMessages`, which is returned by `getTransaction` even when `meta.err` is non-null. Anyone debugging a Solana failure looks at logs first; the prize spec calls this out explicitly.

What we steal: **log retrieval works on failure**. Our `get_transaction_events` returns events from both successful and reverted transactions.

What we don't steal: **unstructured strings**. Solana logs are `Vec<String>`. They're great for humans, awful for indexers. Indexers parse them by string-matching prefixes like `"Program <id> log:"` — brittle, slow, breaks on format changes.

## Solana Anchor events — the discriminator pattern

Anchor's `emit!(MyEvent { x, y })` does this:

```rust
// Inside emit! expansion:
let mut data = MyEvent::DISCRIMINATOR.to_vec();  // 8 bytes from sha256("event:MyEvent")[..8]
data.extend(borsh::to_vec(&event).unwrap());
sol_log_data(&[&data]);
```

`sol_log_data` writes one base64-encoded log line. Indexers scan log lines, b64-decode, match the 8-byte discriminator against a registered event type, then borsh-deserialize the payload.

What we steal: **8-byte discriminator + borsh payload** is the cleanest schema/encoding combo. It needs no off-chain registry; the discriminator is reproducibly derived from the type name.

What we don't steal: **shoving structured data into a string-typed log channel**. This is a Solana legacy constraint. We have a clean journal we can use directly.

## Ethereum `LOG0`–`LOG4` — what NOT to do

EVM logs use up-to-4 hashed topics + data bytes. Stored in receipts, indexed by Bloom filters in block headers. Fast queries. But:

- **Logs are reverted on failure**. The EVM is transactional: a `REVERT` opcode rolls back all state changes including the log buffer. The prize success criterion explicitly forbids this behavior, so the EVM model is the wrong starting point.
- **Topics-vs-data split is a tax**. Forcing indexable fields into hashed topics complicates the API. Modern indexers (subgraph, ponder) sidestep this by parsing all events the same way.
- **ABI lives off-chain**. Brittle: an indexer fed a wrong ABI silently misparses data.

What we steal: **nothing.** The EVM model is the anti-pattern.

What we *do* steal from the post-EVM consensus (subgraph etc.): **the schema discriminant is the indexer's primary key**.

## Cosmos SDK events — the typed key-value pattern

Cosmos events look like:

```go
ctx.EventManager().EmitEvent(sdk.NewEvent(
    "transfer",
    sdk.NewAttribute("recipient", recipient.String()),
    sdk.NewAttribute("amount", amount.String()),
))
```

They serialize into ABCI `Event { type: string, attributes: [(key: bytes, value: bytes)] }`. Returned in the `TxResponse` from `tx_search`. Indexers can `WHERE type = 'transfer' AND attributes.recipient = …`. Tendermint indexes the `(type, key, value)` tuples in a query-optimized store.

What we steal: **first-class RPC retrievability**. Events are part of the protocol's client surface, not a debugging side channel.

What we don't steal: **string-typed attributes**. The lack of binary types means clients re-parse strings to get integers. Our events carry borsh-encoded typed fields.

## NEAR NEP-297 — the JSON-in-log convention

NEAR uses a *convention*: emit a log line starting with `EVENT_JSON:` followed by a JSON object with `{ standard, version, event, data }`. The protocol itself stores the line; indexers parse the convention.

What we steal: **standardized envelope**. Our wire format has a magic prefix, version, and program attribution.

What we don't steal: **JSON in logs**. JSON in a zkVM environment is wasteful (lots of cycles to format strings) and not deterministic in subtle ways (HashMap iteration order, float formatting).

## Substrate / Polkadot events — the metadata-driven pattern

Substrate generates runtime metadata at compile time. Each pallet declares its events, and the runtime knows the type of every field. Clients fetch metadata once and decode all events going forward without per-event schemas.

What we steal: **types are knowable from the program ID + discriminator**. We document a pattern where a program publishes its event schema as a Rust crate; indexers compile against it. No off-chain registry needed.

What we don't steal: **runtime-wide metadata generation**. That's a "framework-wide magic" thing the prize spec calls out as out of scope.

## The synthesis: our chosen model

```
Event wire format = magic(4) || version(1) || frame_len(2 LE) || frame
Frame             = discriminant(8) || program_id(32) || payload_borsh

EventStream       = [frame1, frame2, …, frameN] || trailer(1)
Trailer           = 0x00 (success) | 0x01 (panic) | 0x02 (budget exceeded)
```

Why each piece:

- **Magic prefix** lets the host parser locate the stream even if a future format adds bytes before it (defensive)
- **Frame length** lets indexers skip unknown frames without parsing payload (forward compat)
- **Discriminant** = `BLAKE3(crate_name || "::" || type_name)[..8]`, reproducible from source code
- **Program ID** = `[u32; 8]` per `nssa_core::program::ProgramId`, attributing every event to its emitter
- **Payload** = borsh-encoded fields, deterministic, compact, already a project-wide convention
- **Trailer** distinguishes success/panic/budget-exceeded without needing out-of-band exit-code knowledge

This format combines:

- Anchor's discriminator (compact, no off-chain registry)
- Cosmos's first-class RPC retrievability
- Solana's panic-survival
- Substrate's compile-time-known schemas (via published event-types crates)
- NEAR's standardized envelope

It avoids:

- EVM's revert-on-fail semantics
- Solana's unstructured strings
- Cosmos's string-typed attributes
- JSON
- Runtime-wide metadata frameworks
