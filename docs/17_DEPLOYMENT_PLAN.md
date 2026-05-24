# 17 · Deployment Plan — GitHub + Vercel

## Trigger

This doc fires **when a "core product" exists**, i.e., when the items below are real artifacts (not docs):

- [ ] `nssa_events/` crate compiles and passes its unit tests
- [ ] `events_indexer/` binary runs against a local sequencer
- [ ] `events_cli/` binary decodes a real journal byte stream
- [ ] At least one demo transaction has produced retrievable events end-to-end

If those boxes are unchecked, **deployment is premature**. Today (2026-05-24) all are unchecked — only the docs exist.

## Honest architecture constraint

**Vercel's runtime is Node.js / Edge functions / static assets.** It does NOT natively host:
- Long-running Rust services (axum, the indexer)
- RocksDB / persistent storage volumes
- The LEZ sequencer or any RISC0 component

The realistic split:

| Component | Where it lives | Why |
|---|---|---|
| Web UI (Next.js / Astro) | **Vercel** (static + edge) | Vercel's strength |
| WASM-compiled decoder | **Vercel** (bundled with UI) | Pure-Rust → WASM, no I/O, runs in-browser |
| `events_indexer` HTTP backend | **Fly.io / Railway / VPS** | Rust + SQLite needs a real host |
| LEZ sequencer (for live demo) | **Self-hosted or external testnet RPC** | Heavy: RocksDB + RISC0 |
| GitHub repo (code + docs) | **GitHub** | Source of truth |

## What a reviewer experiences

The public demo URL on Vercel offers three modes, in increasing realism:

1. **Local decode** (no backend): paste hex journal bytes → in-browser WASM decoder yields decoded frames. Zero backend, instant, deterministic. Best for the "explore the wire format" experience.

2. **Fixture browse** (static data): hard-coded set of recorded transactions with known events. Reviewer clicks "Show me a panicked transaction" → renders the fixture. Backend-free, always works.

3. **Live indexer** (backend required): connects to the Fly.io-hosted `events_indexer`, which itself polls a hosted LEZ testnet sequencer. Reviewer sees real recent events. Backend is the failure mode if it's down — degrade gracefully to mode 2.

## Repository layout for deployment

The `events-lp-0012` branch in the LEZ fork becomes the public artifact:

```
logos-execution-zone (fork)
├── nssa_events/                     ← SDK crate (existing plan, doc 06)
├── nssa_events/derive/              ← proc-macro crate
├── programs/events_demo/            ← demo program (doc 11)
├── tools/events_cli/                ← decoder CLI
├── tools/events_indexer/            ← indexer service
├── tools/events_wasm/               ← NEW: WASM bindings for the decoder
├── web/                             ← NEW: Next.js / Astro frontend
│   ├── package.json
│   ├── pages/ or app/
│   ├── public/wasm/                 ← built artifacts from events_wasm
│   └── vercel.json
├── docs/                            ← the research package
│   ├── event-format.md              ← canonical spec (per submission req)
│   ├── deployment.md                ← short version of this doc
│   └── ... (the 17 research docs)
└── .github/workflows/
    ├── ci.yml                       ← cargo + npm tests
    ├── wasm-build.yml               ← rebuild WASM on Rust changes
    └── vercel-deploy.yml            ← preview + production deploys
```

Two crates that don't yet exist in our plan:

- **`tools/events_wasm/`** — re-exports `nssa_events::decoder` compiled to WASM via `wasm-bindgen`. Pure-Rust, no I/O, ~50 lines.
- **`web/`** — Next.js app. Pages: `/decode`, `/browse`, `/spec`, `/`. About 300-500 LoC of React.

## GitHub deployment steps (sequence)

When the core product is ready:

```bash
# 1. Initialize the lez-events working directory as a git repo (if not already part of the LEZ fork)
cd "/Users/warfield/Python experiments/lez-events"
git init
git remote add origin git@github.com:<your-username>/lez-events.git
git add docs/
git commit -m "docs: research package for LEZ structured events"
git push -u origin main

# 2. In the LEZ fork, push the feature branch with the actual code
cd lez-repo
git remote add fork git@github.com:<your-username>/logos-execution-zone.git
git checkout -b events-lp-0012
# ... commits with the SDK, indexer, web, etc. ...
git push -u fork events-lp-0012

# 3. Open a PR to upstream (optional, since LP-0012 is awarded — but still good for community visibility)
gh pr create \
  --repo logos-blockchain/logos-execution-zone \
  --title "RFC: Cross-layer event system (post-LP-0012 design exploration)" \
  --body-file docs/00_EXECUTIVE_SUMMARY.md \
  --draft

# 4. Tag a release for reproducibility
git tag v0.1.0 -m "First public release: SDK + indexer + WASM decoder + Vercel demo"
git push fork v0.1.0
```

## Vercel deployment steps

```bash
# 1. Install vercel CLI (not currently installed on this machine — `npm i -g vercel`)
npm install -g vercel

# 2. From the web/ directory, link and deploy
cd <lez-repo>/web
vercel link                         # interactive: pick or create a project
vercel env add NEXT_PUBLIC_INDEXER_URL production   # https://lez-events-indexer.fly.dev
vercel env add NEXT_PUBLIC_RPC_URL production       # optional: hosted LEZ testnet RPC
vercel --prod                       # ships the production build

# 3. Verify the deployment
curl -I https://<project>.vercel.app/decode    # expect 200
curl -I https://<project>.vercel.app/spec      # expect 200
```

The first deploy auto-configures preview environments for every PR — useful for the team review flow if multiple people contribute.

## vercel.json (annotated)

```json
{
  "buildCommand": "npm run build:wasm && npm run build",
  "outputDirectory": ".next",
  "framework": "nextjs",
  "rewrites": [
    {
      "source": "/api/indexer/:path*",
      "destination": "https://lez-events-indexer.fly.dev/:path*"
    }
  ],
  "headers": [
    {
      "source": "/wasm/(.*)",
      "headers": [
        { "key": "Cache-Control", "value": "public, max-age=31536000, immutable" }
      ]
    }
  ]
}
```

Two non-obvious choices:

- **`build:wasm` runs before `build`** so the WASM artifact is in `public/wasm/` before Next.js bundles. The npm script wraps `wasm-pack build tools/events_wasm --target web --out-dir ../../web/public/wasm`.
- **`/api/indexer/*` rewrites** proxy CORS-prone requests to the Fly.io backend. The browser sees same-origin requests; CORS concerns vanish.

## Indexer backend (Fly.io / Railway / VPS)

The `events_indexer` binary runs on a small container. Dockerfile lives at `tools/events_indexer/Dockerfile`:

```dockerfile
FROM rust:1.83-slim AS builder
WORKDIR /app
COPY . .
RUN cargo build --release -p events_indexer

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y ca-certificates sqlite3 && rm -rf /var/lib/apt/lists/*
COPY --from=builder /app/target/release/events_indexer /usr/local/bin/events_indexer
EXPOSE 9090
ENV RUST_LOG=info
CMD ["events_indexer", "--sqlite", "/data/events.db", "--rpc", "${LEZ_RPC_URL}", "--http-port", "9090"]
```

Fly.io specifics (`fly.toml`):

```toml
app = "lez-events-indexer"
primary_region = "iad"

[mounts]
source = "events_data"
destination = "/data"

[http_service]
internal_port = 9090
auto_stop_machines = "stop"
auto_start_machines = true
```

`auto_stop_machines = "stop"` parks the indexer when idle, costing $0 in compute (Fly free tier). The persistent volume preserves SQLite across restarts. Cold-start adds ~3s to the first request after idleness — acceptable for a demo.

## CI deploy choreography

`.github/workflows/vercel-deploy.yml`:

```yaml
name: Vercel preview + production
on:
  push:
    branches: [events-lp-0012]
  pull_request:
    branches: [events-lp-0012]

jobs:
  deploy:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - name: Set up Rust + wasm-pack
        run: |
          rustup target add wasm32-unknown-unknown
          curl https://rustwasm.github.io/wasm-pack/installer/init.sh -sSf | sh
      - name: Build WASM decoder
        run: wasm-pack build tools/events_wasm --target web --out-dir ../../web/public/wasm
      - name: Install Vercel CLI
        run: npm install -g vercel
      - name: Deploy (production on main, preview otherwise)
        run: |
          if [ "${{ github.event_name }}" = "push" ]; then
            vercel --prod --token ${{ secrets.VERCEL_TOKEN }}
          else
            vercel --token ${{ secrets.VERCEL_TOKEN }}
          fi
```

Required GitHub secrets: `VERCEL_TOKEN`, `VERCEL_ORG_ID`, `VERCEL_PROJECT_ID`.

## Cost analysis

| Component | Provider | Monthly cost |
|---|---|---|
| Vercel hobby | Vercel | $0 (free tier covers personal projects) |
| events_indexer on Fly.io | Fly.io | $0 (free tier: 3 shared VMs, 3GB storage) |
| GitHub | GitHub | $0 (public repo) |
| LEZ testnet RPC | self-hosted or external | $0-20 depending on hosting |
| Domain (optional) | namecheap / similar | ~$1/mo |

Total for the demo: **$0-21/mo**. Affordable indefinitely.

## What gets deployed FIRST (smallest viable)

If you want a demo URL live in 2 hours of work (no full SDK yet), the minimum is:

1. A Next.js app with a `/spec` page that renders `docs/05_WIRE_FORMAT_SPEC.md` via MDX
2. A `/decode` page with a textarea — but the WASM decoder isn't ready, so it shows "coming soon"
3. Push to GitHub, link to Vercel, get a URL

That's a marketing page, not a product. But it IS deployable today against the existing docs.

## Immediately-doable alternative (today, no core product needed)

The docs themselves are publishable as a design RFC right now:

```bash
cd "/Users/warfield/Python experiments/lez-events"
git init
git add docs/
git commit -m "Research package: LEZ structured events design exploration

Independent analysis of the LP-0012 design space, compared against
bristinWild's awarded implementation, with a cross-layer architecture
proposal informed by the build.logos.co three-layer vision."
gh repo create lez-events-research --public --source=. --remote=origin --push
```

The user gets:
- A public GitHub URL to the design analysis
- Anchor for future LP-0011 (Rust SDK draft) or related work
- Credibility artifact (no code yet, but a thorough design package)

This requires no Vercel and no "core product" — it ships **today**.

## Open decisions deferred to deploy time

When this doc fires (core product ready), the decisions to make:

1. **Frontend framework**: Next.js (more ecosystem) vs Astro (faster, simpler). For a 5-page demo, Astro is cleaner.
2. **WASM bridge**: `wasm-bindgen` (more idiomatic) vs `gloo` (slightly less ceremony). `wasm-bindgen` is the safer pick.
3. **Indexer host**: Fly.io (free tier, persistent volume) vs Railway (more polished, ~$5/mo). Fly's free tier wins for a demo.
4. **Domain**: subdomain on a personal site vs new domain. Subdomain is faster; new domain is more memorable for credibility plays.
5. **Hosted RPC**: use a self-run sequencer (cheap, requires uptime) vs hit an external testnet RPC (zero-ops, requires the testnet to be alive). Default to "fixture mode" so the demo works regardless.

## Status today

- Core product: **not yet built** — only research docs exist
- This deployment doc: **captured for future use** so the instruction isn't lost
- Immediate option available: **publish the docs as a public RFC** (one command, no extra work)

When the core product trigger fires, return to this doc and execute the relevant sections.
