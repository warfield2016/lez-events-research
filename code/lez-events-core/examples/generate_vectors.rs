//! Generates canonical test vectors for the LEZ event wire format.
//! Run: `cargo run --example generate_vectors --release`
//! Output: hex-encoded vectors printed as a JSON object suitable for embedding
//! in the static-site demo as `site/fixtures.json`.

use lez_events_core::*;

fn vector(name: &str, kind: &str, stream: &EventStream) -> String {
    let bytes = encode_stream(stream);
    let hex = bytes.iter().map(|b| format!("{:02x}", b)).collect::<String>();
    let events_summary = stream
        .events()
        .iter()
        .map(|e| format!(r#"{{"discriminant":{},"sequence":{},"payload_hex":"{}"}}"#,
            e.discriminant,
            e.sequence,
            e.payload.iter().map(|b| format!("{:02x}", b)).collect::<String>()))
        .collect::<Vec<_>>()
        .join(",");
    let reason = stream.reason().map(|r| format!(r#""{}""#, r.replace('"', "\\\""))).unwrap_or_else(|| "null".into());
    format!(
        r#"  "{name}": {{
    "kind": "{kind}",
    "byte_len": {len},
    "hex": "{hex}",
    "events": [{events_summary}],
    "reason": {reason}
  }}"#,
        len = bytes.len()
    )
}

fn ev(discriminant: u32, sequence: u32, payload: &[u8]) -> EventRecord {
    EventRecord {
        discriminant,
        sequence,
        payload: payload.to_vec(),
    }
}

fn main() {
    let vectors = vec![
        (
            "empty_success",
            "Success",
            EventStream::Success { events: vec![] },
        ),
        (
            "single_event_success",
            "Success",
            EventStream::Success {
                events: vec![ev(1, 0, b"hello")],
            },
        ),
        (
            "three_events_success",
            "Success",
            EventStream::Success {
                events: vec![
                    ev(1, 0, b"alice deposited"),
                    ev(2, 1, b"bob withdrew"),
                    ev(1, 2, b"alice deposited again"),
                ],
            },
        ),
        (
            "failure_with_reason",
            "Failure",
            EventStream::Failure {
                events: vec![
                    ev(1, 0, b"about to check balance"),
                    ev(7, 1, b"InsufficientFunds: requested 1000, available 500"),
                ],
                reason: Some("Insufficient funds".to_string()),
            },
        ),
        (
            "failure_no_reason",
            "Failure",
            EventStream::Failure {
                events: vec![ev(99, 0, b"")],
                reason: None,
            },
        ),
        (
            "demo_token_transfer",
            "Success",
            EventStream::Success {
                events: vec![
                    ev(100, 0, b"\x01transfer_initiated"),
                    ev(101, 1, b"\x02balance_decremented:50"),
                    ev(102, 2, b"\x03balance_incremented:50"),
                    ev(103, 3, b"\x04transfer_completed"),
                ],
            },
        ),
    ];

    println!("{{");
    let parts: Vec<String> = vectors
        .iter()
        .map(|(name, kind, stream)| vector(name, kind, stream))
        .collect();
    println!("{}", parts.join(",\n"));
    println!("}}");
}
