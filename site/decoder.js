// LEZ Event Stream Decoder — JavaScript port
//
// Mirrors the canonical Rust implementation in
// code/lez-events-core/src/lib.rs at the same semver as this repo.
// The fixtures.json file is generated from the Rust crate and used by the
// test runner below to prove byte-for-byte spec conformance.
//
// Borsh wire format reference (https://borsh.io):
//   u32        : 4 bytes little-endian
//   Vec<T>     : u32 length prefix, then N T's
//   Vec<u8>    : u32 length prefix, then N raw bytes
//   String     : u32 length prefix, then N UTF-8 bytes
//   Option<T>  : u8 tag (0 = None, 1 = Some), then T iff tag == 1
//   struct     : fields concatenated in declaration order

export const SUCCESS_SENTINEL = 0x600D_E5E5;
export const FAILURE_SENTINEL = 0xDEAD_FA11;
export const MAX_PAYLOAD_BYTES = 4096;
export const MAX_STREAM_BYTES = 64 * 1024;

// ─── Cursor: tracks position into a Uint8Array ────────────────────────────

class Cursor {
  constructor(bytes) {
    this.bytes = bytes;
    this.pos = 0;
  }
  remaining() { return this.bytes.length - this.pos; }
  ensure(n) {
    if (this.remaining() < n) {
      throw new DecodeError(`unexpected end: need ${n} more bytes, have ${this.remaining()}`);
    }
  }
  readU32LE() {
    this.ensure(4);
    const v = this.bytes[this.pos]
      | (this.bytes[this.pos + 1] << 8)
      | (this.bytes[this.pos + 2] << 16)
      | (this.bytes[this.pos + 3] << 24);
    this.pos += 4;
    // JS bitshifts produce signed 32-bit; coerce to unsigned:
    return v >>> 0;
  }
  readBytes(n) {
    this.ensure(n);
    const out = this.bytes.subarray(this.pos, this.pos + n);
    this.pos += n;
    return out;
  }
  readU8() {
    this.ensure(1);
    return this.bytes[this.pos++];
  }
}

export class DecodeError extends Error {
  constructor(message, kind = "DecodeError") {
    super(message);
    this.name = "DecodeError";
    this.kind = kind;
  }
}

// ─── Hex helpers ─────────────────────────────────────────────────────────

export function hexToBytes(hex) {
  const cleaned = hex.replace(/\s+/g, "").replace(/^0x/, "");
  if (cleaned.length % 2 !== 0) {
    throw new DecodeError("hex input has odd length", "InvalidHex");
  }
  const out = new Uint8Array(cleaned.length / 2);
  for (let i = 0; i < cleaned.length; i += 2) {
    const byte = parseInt(cleaned.substr(i, 2), 16);
    if (Number.isNaN(byte)) {
      throw new DecodeError(`invalid hex pair at offset ${i}`, "InvalidHex");
    }
    out[i / 2] = byte;
  }
  return out;
}

export function bytesToHex(bytes) {
  return Array.from(bytes).map(b => b.toString(16).padStart(2, "0")).join("");
}

export function bytesToUtf8Safe(bytes) {
  try {
    const decoder = new TextDecoder("utf-8", { fatal: true });
    return decoder.decode(bytes);
  } catch {
    return null;
  }
}

// ─── EventRecord ─────────────────────────────────────────────────────────

function decodeEventRecord(cursor) {
  const discriminant = cursor.readU32LE();
  const sequence = cursor.readU32LE();
  const payloadLen = cursor.readU32LE();
  if (payloadLen > MAX_PAYLOAD_BYTES) {
    throw new DecodeError(`payload ${payloadLen}B exceeds ${MAX_PAYLOAD_BYTES}B`, "PayloadTooLarge");
  }
  const payload = cursor.readBytes(payloadLen);
  return {
    discriminant,
    sequence,
    payload: new Uint8Array(payload),
  };
}

// ─── Public decoder ──────────────────────────────────────────────────────

/**
 * Decode an event stream from raw journal bytes.
 * @param {Uint8Array} bytes
 * @returns {{outcome: "Success"|"Failure", events: Array, reason: string|null}}
 */
export function decodeJournal(bytes) {
  if (bytes.length === 0) {
    throw new DecodeError("journal is empty", "Empty");
  }
  if (bytes.length > MAX_STREAM_BYTES) {
    throw new DecodeError(`journal ${bytes.length}B exceeds ${MAX_STREAM_BYTES}B`, "StreamTooLarge");
  }
  if (bytes.length < 4) {
    throw new DecodeError("no event stream sentinel at offset 0", "NoEventStream");
  }

  const cursor = new Cursor(bytes);
  const sentinel = cursor.readU32LE();

  if (sentinel !== SUCCESS_SENTINEL && sentinel !== FAILURE_SENTINEL) {
    throw new DecodeError(
      `no event stream sentinel at offset 0 (got 0x${sentinel.toString(16).padStart(8, "0")})`,
      "NoEventStream"
    );
  }

  const count = cursor.readU32LE();
  const events = [];
  for (let i = 0; i < count; i++) {
    const ev = decodeEventRecord(cursor);
    if (ev.sequence !== i) {
      throw new DecodeError(`sequence gap: expected ${i}, got ${ev.sequence}`, "SequenceGap");
    }
    events.push(ev);
  }

  if (sentinel === SUCCESS_SENTINEL) {
    return { outcome: "Success", events, reason: null };
  }

  // Failure: optional reason follows
  let reason = null;
  if (cursor.remaining() > 0) {
    const tag = cursor.readU8();
    if (tag === 1) {
      const len = cursor.readU32LE();
      const strBytes = cursor.readBytes(len);
      reason = new TextDecoder("utf-8").decode(strBytes);
    } else if (tag !== 0) {
      throw new DecodeError(`invalid Option<String> tag: ${tag}`, "Borsh");
    }
  }
  return { outcome: "Failure", events, reason };
}

// ─── Spec-conformance self-test ──────────────────────────────────────────

/**
 * Run the JS decoder against the Rust-generated fixtures and verify byte-for-byte
 * conformance. Returns { pass: number, fail: number, results: [...] }.
 */
export function runConformanceTests(fixtures) {
  const results = [];
  for (const [name, fixture] of Object.entries(fixtures)) {
    try {
      const bytes = hexToBytes(fixture.hex);
      const decoded = decodeJournal(bytes);
      const expectedEvents = fixture.events;

      // Check outcome
      if (decoded.outcome !== fixture.kind) {
        results.push({ name, pass: false, error: `outcome mismatch: got ${decoded.outcome}, expected ${fixture.kind}` });
        continue;
      }

      // Check event count
      if (decoded.events.length !== expectedEvents.length) {
        results.push({ name, pass: false, error: `event count: got ${decoded.events.length}, expected ${expectedEvents.length}` });
        continue;
      }

      // Check each event
      let perEventOk = true;
      for (let i = 0; i < decoded.events.length; i++) {
        const got = decoded.events[i];
        const want = expectedEvents[i];
        if (got.discriminant !== want.discriminant) {
          results.push({ name, pass: false, error: `event ${i} discriminant: got ${got.discriminant}, expected ${want.discriminant}` });
          perEventOk = false;
          break;
        }
        if (got.sequence !== want.sequence) {
          results.push({ name, pass: false, error: `event ${i} sequence: got ${got.sequence}, expected ${want.sequence}` });
          perEventOk = false;
          break;
        }
        if (bytesToHex(got.payload) !== want.payload_hex) {
          results.push({ name, pass: false, error: `event ${i} payload: got ${bytesToHex(got.payload)}, expected ${want.payload_hex}` });
          perEventOk = false;
          break;
        }
      }
      if (!perEventOk) continue;

      // Check reason
      const expectedReason = fixture.reason;
      if (decoded.reason !== expectedReason) {
        results.push({ name, pass: false, error: `reason: got ${JSON.stringify(decoded.reason)}, expected ${JSON.stringify(expectedReason)}` });
        continue;
      }

      results.push({ name, pass: true });
    } catch (err) {
      results.push({ name, pass: false, error: `${err.kind || err.name}: ${err.message}` });
    }
  }
  const pass = results.filter(r => r.pass).length;
  const fail = results.length - pass;
  return { pass, fail, results };
}
