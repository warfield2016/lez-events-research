# 16 · Ecosystem Fit — Cross-Layer Architecture Reframe

This doc was added after reading [build.logos.co](https://build.logos.co/) and the [lambda-prize README](https://github.com/logos-co/lambda-prize). It reframes the events architecture against the Logos three-layer stack and proposes a better design than either my original v1 or bristinWild's winning entry.

## The decisive new fact

Logos is not "a privacy blockchain with some side projects." It is:

> "A unified, modular ecosystem, accessible through **Logos Core**, a plugin-based runtime that lets developers compose all three layers into privacy-preserving applications."

Three layers (formerly Nomos, Codex, Waku):

- **Blockchain** = LEZ (privacy-preserving L1; the layer the events prize lives in)
- **Storage** = formerly Codex (durable, censorship-resistant data availability)
- **Messaging** = formerly Waku (private peer-to-peer, surveillance-resistant)

Both my v1 design and bristinWild's winning design think of events as **a feature of the Blockchain layer**. That's a mistake. The right framing: **events are a cross-layer message format** that flows naturally between Blockchain (origin), Messaging (distribution), and Storage (archival).

## What gets re-evaluated

### What my v1 got wrong (beyond LP-0012 being closed)

1. **Per-frame `program_id: [u32; 8]` attribution is redundant on-chain** — the sequencer knows it. But it's *essential* off-chain because a Waku peer republishing an event needs the attribution self-contained.
   - **Verdict:** the field is right. The justification was wrong. Attribution belongs in the event, not the wrapper.

2. **The 16 KiB per-tx budget is wrong scale.** Logos Storage (Codex) chunks data in 64 KiB blocks by default. Events naturally batch into Codex blocks. Setting the budget at 16 KiB means a Codex archiver can fit ~4 transactions per block — fine but arbitrary.
   - **Better:** match the budget to Codex's chunk size, or specifically size to amortize archival cost.

3. **The streaming + length-prefix model is wrong** for the cross-layer use case. A Waku subscriber wants atomic, self-contained event messages. Streaming makes sense only inside the LEZ journal (where the panic-survival problem lives).
   - **Verdict:** bristinWild's atomic commit is the right LEZ-side primitive. My streaming model only earns its complexity if we explicitly want the journal to be a debugging stream — which we don't, because events are also a programmatic API.

4. **The `RedactedPrivateEvent` placeholder leaks the discriminant.** In a privacy-preserving network with messaging-layer surveillance resistance, even *which event type fired* is metadata an adversary should not see.
   - **Better:** for private execution, emit zero-information opaque blobs of fixed size buckets (256B, 1KB, 4KB) so a Waku observer cannot distinguish event types by size or count.

### What bristinWild got right (and its limit)

1. **Atomic commit (one `(FAILURE_SENTINEL, Vec<EventRecord>)` tuple per tx)** is the simplest correct primitive. Easy to forward to Waku as one message. Easy to store in Codex as one block.
2. **Sequencer-side `AttributedEvent` wrapper** is clean for the on-chain RPC consumer — but it loses information when the event leaves the chain. A Waku republisher needs to add attribution back in.
3. **u32 program-defined discriminants** are simpler than my BLAKE3 approach — but they require programs to coordinate to avoid collisions. Cross-program-call ambiguity emerges as the ecosystem grows.
4. **4 KiB per-event budget** is conservative but doesn't compose with Codex chunk sizes either.

bristinWild's design ships the v1 minimum viable shape correctly. The cross-layer story is open for v2.

## The improved architecture

Given the three-layer reframe, the architecture I'd propose for a hypothetical LEZ events v2 (or a follow-on LP prize):

### A. Events as content-addressed messages

Each event has a deterministic **CID-compatible identifier**:

```
event_cid = BLAKE3(canonical_borsh_encoding(event_record))
```

The CID is:

- Resolvable on **Blockchain** via `lez_getEventByCID(cid)` RPC
- Resolvable on **Storage** as a Codex block reference
- Resolvable on **Messaging** as a Waku content-hash key

A consumer that holds a `cid` can fetch the same event from any of the three layers and verify it by re-hashing. This is the **uniform identity primitive** that makes events first-class cross-layer objects.

### B. Two-tier discriminant: programmatic + canonical

- **Programmatic discriminant** (bristinWild's u32): used by a program to tag its own events, simple and cheap.
- **Canonical discriminant** (BLAKE3 of `(program_id, programmatic_discriminant)`): globally unique 8-byte ID derived deterministically. Used by indexers and Waku subscribers.

This composes the strengths: simple emission, globally unique identity.

### C. Privacy mode = size-bucketed opaque blobs

In private execution, events become indistinguishable on the wire:

```
private_event = {
    bucket: PrivateEventBucket::Small,  // 256B fixed
    opaque_payload: [u8; 256],          // ChaCha20-encrypted under a viewing key
}
```

A Waku observer sees a sequence of `private_event` blobs of bucket-sized lengths. Cannot distinguish event types. Cannot count distinct types. The viewing-key holder decrypts client-side.

### D. Storage-aware batching

Events for finalized blocks are batched into Codex-aligned chunks (64 KiB default). Indexers (or the chain itself) can publish event archives to Codex with deterministic addressing:

```
codex_addr(block_id, page_index) = BLAKE3(block_id_le_bytes || page_index_le_bytes)
```

A Waku topic subscriber listening for "all events of program X" can backfill missing history from Codex by computing addresses for blocks they missed.

### E. Logos Core plugin surface

Three plugin SDK methods make events first-class in the Logos Core runtime:

```rust
// Subscribe to events as a Waku-topic stream
async fn subscribe_events(filter: EventFilter) -> impl Stream<Item = AttributedEvent>;

// Archive a transaction's events to Codex
async fn archive_events(tx_hash: TxHash, codex_target: CodexAddr) -> Result<CodexCid>;

// Republish a historical event via Messaging (e.g. after sequencer dropout)
async fn republish_event(cid: EventCid, topic: WakuTopic) -> Result<()>;
```

This is the plugin-runtime composability story the lambda-prize README promises.

## Why this matters strategically

For someone building on LEZ today (or pursuing future LP prizes):

1. **A simple LEZ-internal v1 (bristinWild's) ships first.** Real-world adoption proves the demand.
2. **A cross-layer v2 lands as a follow-on prize** that explicitly tests the three-layer composition. Likely candidates from the current prize board:
   - **[LP-0011](https://github.com/logos-co/lambda-prize/blob/main/prizes/LP-0011.md)** (Draft) — Program development tooling: Rust SDK. Natural home for the cross-layer event SDK.
   - **[LP-0008](https://github.com/logos-co/lambda-prize/blob/main/prizes/LP-0008.md)** (Open) — "Autonomous AI Module with Wallet, Storage, AND Messaging." Explicitly demands three-layer composition. Currently being built per the user's notes.

3. **For [LP-0008 specifically](file:///Users/warfield/.claude/projects/-Users-warfield-Python-experiments/memory/project_lp0008_logos_agent.md):** the agent module is itself a Logos Core plugin. The right architecture there has the agent:
   - **Read** state from Blockchain via the wallet binding (LEZ RPC)
   - **Receive** instructions via Messaging (Waku-topic subscription, A2A protocol)
   - **Persist** its memory/conversation history via Storage (Codex addresses)
   - **Compose** with the (eventually) cross-layer events SDK to react to on-chain events

The same three-layer thinking that improves the events architecture is the **win condition** for LP-0008 — Beach-Bum's prior attempt failed because it didn't actually compose the three. A submission that does will land cleanly.

## Update to the design comparison

Adding ecosystem-fit as a fourth dimension:

| Aspect | This package's v1 | bristinWild's v1 | Improved v2 (this doc) |
|---|---|---|---|
| Discriminant | 8 bytes BLAKE3 | 4 bytes program-defined | Two-tier: u32 emit + BLAKE3 canonical |
| Failure marker | `0xFF 0x01` trailer | `0xDEAD_FA11` sentinel | Sentinel (same as bristinWild) |
| Emission model | Streaming | Atomic | Atomic at journal; streaming via Waku |
| Attribution | Per-frame `program_id` | Sequencer wraps | Self-contained for cross-layer |
| Size budget | 16 KiB / tx | 4 KiB / event | Codex-chunk-aligned (64 KiB / block batch) |
| Privacy mode | Redact (leaks type) | (Not defined) | Size-bucketed opaque blobs |
| Cross-layer story | None | None | CID-addressed, plugin SDK |
| Logos Core compat | None | None | First-class plugin methods |

## What to take away

1. **Both v1 designs were technically sound but ecosystem-narrow.** Neither thought about Waku/Codex composition. That's not a knock on bristinWild — the prize spec didn't require it.
2. **The right architecture is "events as cross-layer messages."** This is the design language the Logos team is building toward.
3. **For ongoing work (LP-0008): apply the same lens.** An agent module that genuinely composes the three layers is the differentiator that beats Beach-Bum's earlier attempt.
4. **For future LP prizes targeting events:** LP-0011 (Rust SDK, Draft) is the natural home. When it opens, this analysis is the design basis.

## Pointers and provenance

- The three-layer architecture is documented in:
  - [Logos tech stack page](https://logos.co/tech-stack)
  - [Lambda Prize README "About Logos" section](https://github.com/logos-co/lambda-prize/blob/main/README.md)
  - [Logos 2026 dev retrospective](https://press.logos.co/article/2025-dev-retrospective)
  - [Codex+Waku Threshold Access Control integration](https://docs.taco.build/for-developers/access-control/integrations/waku-+-codex) (an existing pattern of cross-layer composition)
- "Logos Circles" are social/governance entities (local community chapters), NOT a technical concept. The "Logos Circle: N/A" field in prize specs means "no specific Circle is sponsoring this prize." Architecturally irrelevant.
- "Logos Core" is the plugin-based runtime promised by the unification. It is not yet a fully-published API; the abstraction we sketch here ("subscribe_events / archive_events / republish_event") is forward-looking and would itself be the basis of a future LP prize.
