// LEZ Event Decoder — page controller
//
// Loads fixtures.json, populates example buttons, wires the decode UI,
// and runs the spec-conformance self-test on page load.

import {
  decodeJournal,
  hexToBytes,
  bytesToHex,
  bytesToUtf8Safe,
  runConformanceTests,
  DecodeError,
} from "./decoder.js";

let fixtures = {};

async function loadFixtures() {
  try {
    const res = await fetch("./fixtures.json");
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    fixtures = await res.json();
  } catch (err) {
    console.warn("fixtures.json failed to load:", err);
    fixtures = {};
  }
}

function renderExampleButtons() {
  const container = document.getElementById("example-buttons");
  container.innerHTML = "";
  for (const [name, fixture] of Object.entries(fixtures)) {
    const btn = document.createElement("button");
    btn.textContent = name.replaceAll("_", " ");
    btn.title = `${fixture.kind}, ${fixture.byte_len}B, ${fixture.events.length} events`;
    btn.addEventListener("click", () => {
      document.getElementById("hex-input").value = fixture.hex;
      handleDecode();
    });
    container.appendChild(btn);
  }
}

function renderConformanceResults() {
  const container = document.getElementById("conformance-results");
  if (Object.keys(fixtures).length === 0) {
    container.innerHTML = `<p style="color:var(--muted)">fixtures.json failed to load — conformance test skipped.</p>`;
    return;
  }
  const { pass, fail, results } = runConformanceTests(fixtures);
  const summary = document.createElement("div");
  summary.className = "conformance-summary";
  summary.innerHTML = fail === 0
    ? `<span style="color:var(--success)">✓ ${pass}/${pass + fail} fixtures pass</span> — JS decoder matches Rust canonical implementation byte-for-byte`
    : `<span style="color:var(--failure)">✗ ${fail} of ${pass + fail} fixtures failed</span> — spec drift detected; check console`;
  container.innerHTML = "";
  container.appendChild(summary);
  for (const r of results) {
    const row = document.createElement("div");
    row.className = `conformance-row ${r.pass ? "pass" : "fail"}`;
    row.innerHTML = `
      <span class="status">${r.pass ? "PASS" : "FAIL"}</span>
      <span>${r.name}</span>
      ${r.error ? `<span style="color:var(--muted);margin-left:auto">${r.error}</span>` : ""}
    `;
    container.appendChild(row);
  }
}

function renderDecodedEvent(event) {
  const utf8 = bytesToUtf8Safe(event.payload);
  const hex = bytesToHex(event.payload);
  return `
    <div class="event-card">
      <div class="event-header">
        <span class="event-discriminant">discriminant: ${event.discriminant}</span>
        <span>sequence: ${event.sequence}</span>
        <span>${event.payload.length}B</span>
      </div>
      <div class="event-payload">
        ${utf8 !== null ? `<div class="event-payload-utf8">"${escapeHtml(utf8)}"</div>` : ""}
        <div class="event-payload-hex">${hex || "(empty)"}</div>
      </div>
    </div>
  `;
}

function escapeHtml(s) {
  return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

function handleDecode() {
  const hex = document.getElementById("hex-input").value.trim();
  const result = document.getElementById("result");
  const info = document.getElementById("stream-info");

  if (!hex) {
    result.innerHTML = `<p style="color:var(--muted)">Paste hex bytes or click an example to decode.</p>`;
    info.textContent = "";
    return;
  }

  try {
    const bytes = hexToBytes(hex);
    info.textContent = `${bytes.length} bytes`;

    const decoded = decodeJournal(bytes);

    const outcomeBadge = decoded.outcome === "Success"
      ? `<span class="outcome-badge outcome-success">Success</span>`
      : `<span class="outcome-badge outcome-failure">Failure</span>`;

    const reasonHtml = decoded.reason
      ? `<p class="reason">reason: "${escapeHtml(decoded.reason)}"</p>`
      : "";

    const eventsHtml = decoded.events.length === 0
      ? `<p style="color:var(--muted);margin-top:1rem">No events in this stream.</p>`
      : decoded.events.map(renderDecodedEvent).join("");

    result.innerHTML = `
      <div>
        ${outcomeBadge}
        <span style="margin-left:0.5rem;color:var(--muted)">${decoded.events.length} event${decoded.events.length === 1 ? "" : "s"}</span>
      </div>
      ${reasonHtml}
      ${eventsHtml}
    `;
  } catch (err) {
    const kind = err.kind || err.name || "Error";
    result.innerHTML = `
      <div class="error-box">
        <span class="outcome-badge outcome-error">${escapeHtml(kind)}</span>
        <p style="margin:0.5rem 0 0">${escapeHtml(err.message)}</p>
      </div>
    `;
    info.textContent = "";
  }
}

function handleClear() {
  document.getElementById("hex-input").value = "";
  document.getElementById("result").innerHTML = "";
  document.getElementById("stream-info").textContent = "";
}

async function init() {
  await loadFixtures();
  renderExampleButtons();
  renderConformanceResults();

  document.getElementById("decode-btn").addEventListener("click", handleDecode);
  document.getElementById("clear-btn").addEventListener("click", handleClear);
  document.getElementById("hex-input").addEventListener("keydown", (e) => {
    if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      handleDecode();
    }
  });
}

init();
