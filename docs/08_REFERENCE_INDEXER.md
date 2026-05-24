# 08 · Reference Indexer

The prize requires a "reference indexer example (can be minimal)." Minimal is the keyword — we ship something that proves indexer-friendliness without becoming a full hosted indexer service.

## What "minimal" means

The reference indexer is a single binary that:

- Polls the sequencer for new blocks (or subscribes if the existing indexer's pub/sub is available)
- For each transaction, calls `get_transaction_events(hash)`
- Decodes events against a registered type dictionary
- Inserts into a local SQLite database with a clean schema
- Exposes a tiny HTTP query interface for "show me all events of type X" and "show me events for transaction Y"

That's it. ~400 LoC of Rust. We deliberately avoid:

- Postgres / cloud DBs
- Web UIs
- Authentication
- Long-running queues / Kafka / etc.
- Complex schema migrations

A real production indexer (Subgraph, Ponder-style) is out of scope. What we ship demonstrates that **a real production indexer COULD be built easily** on the wire format.

## Crate layout

```
tools/events_indexer/
├── Cargo.toml
├── src/
│   ├── main.rs              # CLI entry, config loading, run loop
│   ├── poll.rs              # block + tx polling against sequencer RPC
│   ├── schema.rs            # SQLite schema + migration
│   ├── store.rs             # event insertion + queries
│   ├── types.rs             # registered event type definitions
│   └── server.rs            # HTTP query interface (axum)
└── README.md
```

## SQLite schema

```sql
CREATE TABLE events (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    tx_hash         BLOB    NOT NULL,
    block_id        INTEGER NOT NULL,
    block_timestamp INTEGER NOT NULL,
    emit_order      INTEGER NOT NULL,            -- 0-based within transaction
    program_id      BLOB    NOT NULL,            -- 32 bytes
    discriminant    BLOB    NOT NULL,            -- 8 bytes
    type_name       TEXT,                        -- nullable; only set if discriminant is recognized
    payload_borsh   BLOB    NOT NULL,            -- raw payload
    payload_json    TEXT,                        -- decoded JSON if type_name is known
    UNIQUE (tx_hash, emit_order)
);

CREATE INDEX idx_events_tx       ON events (tx_hash);
CREATE INDEX idx_events_block    ON events (block_id);
CREATE INDEX idx_events_disc     ON events (discriminant);
CREATE INDEX idx_events_program  ON events (program_id, discriminant);
CREATE INDEX idx_events_type     ON events (type_name);
```

Choices worth flagging:

- **`emit_order` is a real column**, not just relying on insertion order. Indexes are commonly queried with `ORDER BY tx_hash, emit_order`.
- **Discriminant is indexed.** This is the primary key for type-filtered queries even when type_name is unknown.
- **`payload_json` is denormalized.** Querying typed fields via `JSON_EXTRACT(payload_json, '$.amount') > 100` is fine for the reference indexer. Production indexers would lift fields into proper columns per event type.

## Type registration

A real indexer needs to know which discriminants map to which Rust types. We expose a builder pattern:

```rust
use nssa_events::DecodedEvent;
use nssa_events_indexer::IndexerBuilder;

fn main() {
    let indexer = IndexerBuilder::new()
        .sqlite_path("./events.db")
        .rpc_url("http://localhost:8080")
        .register::<token_program_events::TransferCompleted>()
        .register::<token_program_events::InsufficientFunds>()
        .register::<vault_program_events::Liquidation>()
        .build()?;

    indexer.run().await?;
}
```

Each `register::<T>()` call:

- Computes `T::DISCRIMINANT` at compile time
- Captures a deserializer closure: `Box<dyn Fn(&[u8]) -> Result<serde_json::Value, _>>`
- Stores `(discriminant, qualified_name, deserializer)` in the indexer's type table

For events whose discriminant isn't registered, the indexer still records the raw bytes — leaving `type_name` and `payload_json` as NULL. Downstream consumers can backfill later as type definitions become available.

## Polling loop

```rust
async fn run_loop(state: IndexerState) -> Result<()> {
    let mut last_block = state.load_last_indexed_block().await?;

    loop {
        let head = state.rpc.get_last_block_id().await?;
        if head <= last_block {
            tokio::time::sleep(Duration::from_secs(2)).await;
            continue;
        }

        for block_id in (last_block + 1)..=head {
            let block = state.rpc.get_block(block_id).await?.context("missing block")?;
            for tx in &block.transactions {
                let tx_hash = tx.hash();
                let events = state.rpc.get_transaction_events(tx_hash).await
                    .unwrap_or_default();  // missing events = empty, not error
                state.store.insert_events(tx_hash, block_id, block.timestamp, &events).await?;
            }
            state.save_last_indexed_block(block_id).await?;
            last_block = block_id;
        }
    }
}
```

A real indexer would use the batch RPC (`get_transaction_events_batch`) for efficiency; the reference one uses per-tx calls to keep the code obvious.

## Query interface

The HTTP server exposes:

```
GET /events?type=token_program::events::TransferCompleted&limit=100
    → JSON array of decoded events

GET /events?tx_hash=0xabc123...
    → JSON array of all events for one transaction, in emit_order

GET /events?program=0x...&since_block=12345
    → JSON array of events from a specific program after a block

GET /stats
    → { total_events, events_by_type: {...}, latest_block_indexed }
```

Implemented in axum with 4 routes total. ~80 LoC.

## What this demonstrates

The reference indexer demonstrates three things to evaluators:

1. **The wire format is parseable** without specialized infrastructure. SQLite + a small Rust binary is enough.
2. **Type discriminants are useful primary keys** for type-filtered queries.
3. **Unknown events are still useful** — the raw payload is preserved.

A reviewer who clones the repo can:

```bash
just run-sequencer &       # in one terminal
just run-events-indexer &  # in another
just demo-events           # emits some events
curl http://localhost:9090/events  # see the indexed result
```

That's the full reference indexer experience.

## Future extensions (not in v1)

- **Subscribe instead of poll.** The sequencer would expose a WebSocket subscription for new events. Trivial extension once `jsonrpsee_subscriptions` is set up.
- **Reorg handling.** LEZ doesn't reorg today (deterministic finality), but future protocol changes could introduce them.
- **Schema migrations.** Right now the SQLite schema is fixed. Future indexers may want column-per-field projections.
- **Multi-network.** One indexer instance handles one sequencer. Multiplexing is straightforward but out of scope.

Documenting these as future work in the indexer's README signals scope discipline to evaluators.
