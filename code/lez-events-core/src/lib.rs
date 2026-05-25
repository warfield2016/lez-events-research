//! # lez-events-core
//!
//! Canonical encoder + decoder for the **LEZ Structured Event** wire format.
//!
//! This crate is the reference implementation accompanying the design RFC at
//! <https://github.com/warfield2016/lez-events-research>. It mirrors the wire
//! format described in `docs/05_WIRE_FORMAT_SPEC.md`, with the improvements
//! from `docs/16_ECOSYSTEM_FIT.md` (cross-layer CID, two-tier discriminants).
//!
//! ## Wire format (improved per ecosystem-fit doc)
//!
//! ```text
//! EventStream = Borsh-encoded enum:
//!     Success { events: Vec<EventRecord> }
//!     Failure { events: Vec<EventRecord>, reason: Option<String> }
//!
//! A journal containing events is prefixed with a 4-byte sentinel that
//! distinguishes a structured-event journal from a legacy ProgramOutput:
//!     SUCCESS_SENTINEL = 0x600D_E5E5  ("good esses")
//!     FAILURE_SENTINEL = 0xDEAD_FA11  (bristinWild's original choice)
//!
//! Decoders look for one of these sentinels at offset 0 of the journal.
//! If present, the remainder is Borsh-decoded as Vec<EventRecord>.
//! If absent, the journal is a legacy ProgramOutput (caller handles).
//! ```
//!
//! ## Cross-layer event CID
//!
//! Every event has a deterministic 8-byte identifier derived from
//! `BLAKE3("lez-event:" || program_id || discriminant_le || payload)`.
//! The CID is suitable as a primary key in Logos Storage (Codex), a topic
//! hash in Logos Messaging (Waku), and an index in any external indexer.

#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

use borsh::{BorshDeserialize, BorshSerialize};

/// Sentinel committed at offset 0 of the journal on **normal completion** of a program
/// that emitted events. A decoder seeing this prefix knows to parse the remainder as
/// `Vec<EventRecord>` representing the successful event stream.
pub const SUCCESS_SENTINEL: u32 = 0x600D_E5E5;

/// Sentinel committed at offset 0 of the journal on **abnormal completion** (panic, halt,
/// budget exceeded) of a program that emitted events. Mirrors bristinWild's winning design
/// (PR #14 in `logos-co/lambda-prize`). A decoder seeing this knows events were emitted but
/// state changes are NOT to be applied.
pub const FAILURE_SENTINEL: u32 = 0xDEAD_FA11;

/// Maximum bytes per single event payload. Matches bristinWild's reference (4 KiB).
/// See `docs/16_ECOSYSTEM_FIT.md` for the rationale on chunk-size alignment with Codex.
pub const MAX_PAYLOAD_BYTES: usize = 4096;

/// Maximum total event-stream bytes per transaction. Conservative default.
pub const MAX_STREAM_BYTES: usize = 64 * 1024;

/// A single event emitted by a LEZ program.
///
/// - `discriminant`: program-defined u32 tag. Programs choose their own (e.g. 1 = InsufficientFunds).
///   Globally-unique CID is derivable from `(program_id, discriminant, payload)` — see [`event_cid`].
/// - `sequence`: monotonically increasing within a single transaction. Decoders must verify the
///   sequence is dense (0, 1, 2, ...) and reject otherwise.
/// - `payload`: Borsh-encoded fields for the event-specific type. Caller decodes against their
///   own known type given the discriminant.
#[derive(Debug, Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct EventRecord {
    pub discriminant: u32,
    pub sequence: u32,
    pub payload: Vec<u8>,
}

/// A decoded event stream. The outcome variant indicates whether the transaction's state changes
/// should be applied (Success) or discarded (Failure).
#[derive(Debug, Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum EventStream {
    Success {
        events: Vec<EventRecord>,
    },
    Failure {
        events: Vec<EventRecord>,
        /// Optional human-readable reason (e.g. panic message). MAY be redacted in privacy mode.
        reason: Option<String>,
    },
}

impl EventStream {
    /// Returns the events regardless of outcome.
    pub fn events(&self) -> &[EventRecord] {
        match self {
            Self::Success { events } | Self::Failure { events, .. } => events,
        }
    }

    /// Returns true iff this represents a successful execution where state changes should apply.
    pub fn is_success(&self) -> bool {
        matches!(self, Self::Success { .. })
    }

    /// Returns the failure reason if present.
    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::Failure { reason, .. } => reason.as_deref(),
            _ => None,
        }
    }
}

/// Errors returned by the decoder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    /// Journal is empty.
    Empty,
    /// First 4 bytes are neither `SUCCESS_SENTINEL` nor `FAILURE_SENTINEL`. Caller should treat
    /// the journal as a legacy ProgramOutput (no events).
    NoEventStream,
    /// Borsh deserialization of the event vector failed.
    Borsh(&'static str),
    /// Sequence numbers are not dense (0, 1, 2, ...).
    SequenceGap { expected: u32, actual: u32 },
    /// An event payload exceeds `MAX_PAYLOAD_BYTES`.
    PayloadTooLarge { index: usize, len: usize },
    /// Total stream exceeds `MAX_STREAM_BYTES`.
    StreamTooLarge { len: usize },
}

impl core::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Empty => f.write_str("journal is empty"),
            Self::NoEventStream => f.write_str("no event stream sentinel at offset 0"),
            Self::Borsh(msg) => write!(f, "borsh decode failure: {msg}"),
            Self::SequenceGap { expected, actual } => {
                write!(f, "sequence gap: expected {expected}, got {actual}")
            }
            Self::PayloadTooLarge { index, len } => {
                write!(f, "event {index} payload {len}B exceeds {MAX_PAYLOAD_BYTES}B")
            }
            Self::StreamTooLarge { len } => {
                write!(f, "total stream {len}B exceeds {MAX_STREAM_BYTES}B")
            }
        }
    }
}

#[cfg(feature = "std")]
impl std::error::Error for DecodeError {}

// ─── Encoding ───────────────────────────────────────────────────────────────

/// Encode an [`EventStream`] for inclusion in a journal. The output is a 4-byte sentinel
/// followed by the borsh-encoded `Vec<EventRecord>` (and optional reason for failures).
///
/// The body is NOT just `borsh::to_vec(stream)` because Borsh enums encode their variant
/// discriminant as 1 byte — we want a 4-byte sentinel so journals are unambiguous with
/// raw u32-prefixed data. So we hand-write the framing.
pub fn encode_stream(stream: &EventStream) -> Vec<u8> {
    let sentinel: u32 = if stream.is_success() {
        SUCCESS_SENTINEL
    } else {
        FAILURE_SENTINEL
    };

    let mut out = Vec::with_capacity(8 + stream.events().len() * 32);
    out.extend_from_slice(&sentinel.to_le_bytes());

    let events = stream.events();
    borsh::to_writer(&mut out, &events).expect("borsh serialization of Vec<EventRecord> must succeed");

    if let EventStream::Failure { reason, .. } = stream {
        borsh::to_writer(&mut out, reason).expect("borsh serialization of Option<String> must succeed");
    }

    out
}

// ─── Decoding ───────────────────────────────────────────────────────────────

/// Decode an [`EventStream`] from a journal. Returns `Err(DecodeError::NoEventStream)` if
/// the journal does not begin with one of the sentinel u32 values, signaling to the caller
/// that this is a legacy ProgramOutput journal.
pub fn decode_journal(bytes: &[u8]) -> Result<EventStream, DecodeError> {
    if bytes.is_empty() {
        return Err(DecodeError::Empty);
    }
    if bytes.len() > MAX_STREAM_BYTES {
        return Err(DecodeError::StreamTooLarge { len: bytes.len() });
    }
    if bytes.len() < 4 {
        return Err(DecodeError::NoEventStream);
    }

    let sentinel = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);

    // Check sentinel validity BEFORE attempting Borsh decode of the body.
    // Otherwise a legacy ProgramOutput journal returns DecodeError::Borsh instead of the
    // cleaner DecodeError::NoEventStream, leading callers to think the stream was corrupt
    // rather than absent.
    if sentinel != SUCCESS_SENTINEL && sentinel != FAILURE_SENTINEL {
        return Err(DecodeError::NoEventStream);
    }

    let body = &bytes[4..];
    let mut cursor: &[u8] = body;
    let events: Vec<EventRecord> = BorshDeserialize::deserialize(&mut cursor)
        .map_err(|_| DecodeError::Borsh("Vec<EventRecord>"))?;

    // Validate sequence density and payload sizes.
    for (idx, ev) in events.iter().enumerate() {
        let expected = idx as u32;
        if ev.sequence != expected {
            return Err(DecodeError::SequenceGap { expected, actual: ev.sequence });
        }
        if ev.payload.len() > MAX_PAYLOAD_BYTES {
            return Err(DecodeError::PayloadTooLarge { index: idx, len: ev.payload.len() });
        }
    }

    match sentinel {
        SUCCESS_SENTINEL => Ok(EventStream::Success { events }),
        FAILURE_SENTINEL => {
            // Optional reason follows; tolerate absence for back-compat.
            let reason: Option<String> = if cursor.is_empty() {
                None
            } else {
                BorshDeserialize::deserialize(&mut cursor)
                    .map_err(|_| DecodeError::Borsh("Option<String>"))?
            };
            Ok(EventStream::Failure { events, reason })
        }
        _ => unreachable!("sentinel validity was checked above"),
    }
}

// ─── Cross-layer CID (per docs/16_ECOSYSTEM_FIT.md) ─────────────────────────

/// Compute the 8-byte canonical CID for an event. Uniquely identifies the event across
/// all three Logos layers (Blockchain RPC, Storage block, Messaging topic).
///
/// `cid = BLAKE3("lez-event:" || program_id || discriminant_le || payload)[..8]`
///
/// The 10-byte domain prefix prevents accidental collisions with other BLAKE3-derived
/// identifiers in the Logos ecosystem.
pub fn event_cid(program_id: &[u8; 32], record: &EventRecord) -> [u8; 8] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"lez-event:");
    hasher.update(program_id);
    hasher.update(&record.discriminant.to_le_bytes());
    hasher.update(&record.payload);
    let mut out = [0u8; 8];
    out.copy_from_slice(&hasher.finalize().as_bytes()[..8]);
    out
}

// ─── Unit tests ─────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_events(n: u32) -> Vec<EventRecord> {
        (0..n)
            .map(|i| EventRecord {
                discriminant: 1 + i,
                sequence: i,
                payload: alloc::format!("event-{i}").into_bytes(),
            })
            .collect()
    }

    #[test]
    fn success_roundtrip_empty() {
        let stream = EventStream::Success { events: vec![] };
        let bytes = encode_stream(&stream);
        let decoded = decode_journal(&bytes).unwrap();
        assert_eq!(decoded, stream);
    }

    #[test]
    fn success_roundtrip_three() {
        let stream = EventStream::Success { events: sample_events(3) };
        let bytes = encode_stream(&stream);
        let decoded = decode_journal(&bytes).unwrap();
        assert_eq!(decoded, stream);
        assert!(decoded.is_success());
    }

    #[test]
    fn failure_roundtrip_with_reason() {
        let stream = EventStream::Failure {
            events: sample_events(2),
            reason: Some("insufficient funds".into()),
        };
        let bytes = encode_stream(&stream);
        let decoded = decode_journal(&bytes).unwrap();
        assert_eq!(decoded, stream);
        assert!(!decoded.is_success());
        assert_eq!(decoded.reason(), Some("insufficient funds"));
    }

    #[test]
    fn failure_roundtrip_without_reason() {
        let stream = EventStream::Failure {
            events: sample_events(1),
            reason: None,
        };
        let bytes = encode_stream(&stream);
        let decoded = decode_journal(&bytes).unwrap();
        assert_eq!(decoded, stream);
    }

    #[test]
    fn legacy_journal_returns_no_event_stream() {
        // First 4 bytes are not a sentinel
        let legacy = vec![0xAB, 0xCD, 0xEF, 0x12, 0x34, 0x56];
        assert_eq!(decode_journal(&legacy), Err(DecodeError::NoEventStream));
    }

    #[test]
    fn empty_journal_returns_empty_error() {
        assert_eq!(decode_journal(&[]), Err(DecodeError::Empty));
    }

    #[test]
    fn sequence_gap_is_detected() {
        let stream = EventStream::Success {
            events: vec![
                EventRecord { discriminant: 1, sequence: 0, payload: vec![] },
                EventRecord { discriminant: 2, sequence: 2, payload: vec![] }, // gap!
            ],
        };
        let bytes = encode_stream(&stream);
        assert_eq!(
            decode_journal(&bytes),
            Err(DecodeError::SequenceGap { expected: 1, actual: 2 })
        );
    }

    #[test]
    fn oversized_payload_is_rejected() {
        let stream = EventStream::Success {
            events: vec![EventRecord {
                discriminant: 1,
                sequence: 0,
                payload: vec![0xFF; MAX_PAYLOAD_BYTES + 1],
            }],
        };
        let bytes = encode_stream(&stream);
        assert_eq!(
            decode_journal(&bytes),
            Err(DecodeError::PayloadTooLarge {
                index: 0,
                len: MAX_PAYLOAD_BYTES + 1,
            })
        );
    }

    #[test]
    fn event_cid_is_deterministic() {
        let pid = [0x42u8; 32];
        let record = EventRecord {
            discriminant: 7,
            sequence: 0,
            payload: b"hello".to_vec(),
        };
        let cid1 = event_cid(&pid, &record);
        let cid2 = event_cid(&pid, &record);
        assert_eq!(cid1, cid2);
    }

    #[test]
    fn event_cid_differs_for_different_inputs() {
        let pid1 = [0x42u8; 32];
        let pid2 = [0x43u8; 32];
        let record_a = EventRecord { discriminant: 1, sequence: 0, payload: vec![1, 2, 3] };
        let record_b = EventRecord { discriminant: 2, sequence: 0, payload: vec![1, 2, 3] };
        let record_c = EventRecord { discriminant: 1, sequence: 0, payload: vec![1, 2, 4] };
        assert_ne!(event_cid(&pid1, &record_a), event_cid(&pid2, &record_a));
        assert_ne!(event_cid(&pid1, &record_a), event_cid(&pid1, &record_b));
        assert_ne!(event_cid(&pid1, &record_a), event_cid(&pid1, &record_c));
        // sequence does NOT enter the CID (it's a per-tx ordering field, not identity)
        let record_a_seq_5 = EventRecord { sequence: 5, ..record_a.clone() };
        assert_eq!(event_cid(&pid1, &record_a), event_cid(&pid1, &record_a_seq_5));
    }

    #[test]
    fn sentinels_are_pinned_values() {
        // Pin the constants so changing them is loud
        assert_eq!(SUCCESS_SENTINEL, 0x600D_E5E5);
        assert_eq!(FAILURE_SENTINEL, 0xDEAD_FA11);
    }
}
