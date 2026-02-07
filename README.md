# t3133 — Event Tempo Tachymeter

A real-time event rate measurement system inspired by the tachymeter bezel on chronograph watches. Instead of counting aggregate totals, t3133 measures the **tempo** between individual events — `T = P / t` — giving you an instant feel for how fast (and how steadily) your services are running.

Built as an **MCP server** (Model Context Protocol) so AI agents can monitor, query, and reason about your infrastructure's heartbeat.

## How It Works

A traditional tachymeter on a watch works like this: you start the chronograph, observe one event (say, a car passing a mile marker), and the tachymeter scale instantly tells you the rate — "that's 120 mph." No need to count 60 minutes of cars.

t3133 does the same for your services:

1. **Ping** — each service fires a lightweight HTTP call on every event (request, job, webhook, etc.)
2. **Chronograph** — you open a measurement window (e.g., 60 seconds) on a repeating cycle
3. **Reading** — when the window closes, t3133 computes the rate, average gap, and rhythm stability
4. **Vector Store** — readings are persisted and searchable by pattern similarity

## Key Concepts

| Concept | Description |
|---------|-------------|
| **Ping** | A single unit event from a service. Fire-and-forget, ephemeral. |
| **Channel** | Optional sub-stream per service (e.g., `checkout-api:requests`, `checkout-api:redis`). |
| **Chronograph** | A repeating measurement cycle: open window → count pings → close → compute reading. |
| **Reading** | The result: rate (T=P/t), rhythm stability (0-1), average gap, ping count. |
| **Rhythm Stability** | How consistent the gaps between pings are. 1.0 = perfect metronome, 0.0 = chaotic. |

## Architecture

```
src/
├── main.rs              # Entry point, transport mode selection
├── engine/
│   └── mod.rs           # Core tachymeter engine (pings, windows, readings)
├── storage.rs           # Embedded vector store (JSONL + cosine similarity)
├── ui.rs                # TV dashboard (embedded HTML/CSS/JS)
├── core/
│   ├── mod.rs           # Core module exports
│   ├── server.rs        # MCP server, HTTP endpoints, STDIO handler
│   └── utils.rs         # Environment variable helpers
└── tools/
    ├── mod.rs           # Tool registration
    ├── ping.rs          # Record events (with optional channel)
    ├── chronograph.rs   # Start/stop measurement cycles
    ├── services.rs      # List active services
    ├── readings.rs      # Retrieve stored readings
    └── similar.rs       # Vector similarity search
```

## Quick Start

### Prerequisites

- Rust (edition 2024)
- Docker & Kubernetes (optional, for deployment)

### Build & Run

```bash
# Build
cargo build --release

# Run in HTTP mode
MCP_TRANSPORT_MODE=http ./target/release/t3133

# Run in STDIO mode (for MCP Inspector)
./target/release/t3133
```

### Send Your First Pings

```bash
# Simple ping
curl -X POST http://localhost:3000/ping/checkout-api

# Ping with channel
curl -X POST http://localhost:3000/ping/checkout-api/requests
curl -X POST http://localhost:3000/ping/checkout-api/redis

# Start measuring (10s window, every 60s)
curl -X POST http://localhost:3000/mcp \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{
    "name":"set_chronograph",
    "arguments":{"service":"checkout-api:requests","window_secs":10,"interval_secs":60}
  }}'
```

### TV Dashboard

Open `http://localhost:3000/ui` in a browser. Dark-themed, auto-refreshing, designed for a TV on the wall.

### Demo Script

```bash
chmod +x demo.sh
./demo.sh http://localhost:3000
```

Spins up 6 ping streams across 3 services with multiple channels, sets chronographs, and prints readings every 30 seconds.

## Channels

A single service can emit different types of events. Use **channels** to track them separately:

| HTTP Endpoint | Internal Key | What It Tracks |
|---------------|-------------|----------------|
| `POST /ping/checkout-api` | `checkout-api` | All events (no channel) |
| `POST /ping/checkout-api/requests` | `checkout-api:requests` | Customer HTTP requests |
| `POST /ping/checkout-api/redis` | `checkout-api:redis` | Redis cache events |
| `POST /ping/checkout-api/webhooks` | `checkout-api:webhooks` | Outbound webhook calls |

Via MCP tool:
```json
{"name": "ping", "arguments": {"service": "checkout-api", "ch": "requests"}}
```

Each `service:channel` pair gets its own pings, chronograph, readings, and dashboard card.

## MCP Tools

All tools return compact JSON/NDJSON for token efficiency.

### ping

Record a unit event.

| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `service` | string | yes | Service name |
| `ch` | string | no | Channel (e.g., `requests`, `redis`) |

### set_chronograph

Start a repeating measurement cycle.

| Parameter | Type | Required | Default | Description |
|-----------|------|----------|---------|-------------|
| `service` | string | yes | — | Service or `service:channel` |
| `window_secs` | integer | no | 60 | Measurement window duration |
| `interval_secs` | integer | no | 600 | Cycle start-to-start interval |
| `period_secs` | integer | no | 3600 | P in T=P/t (3600 = events/hour) |

### stop_chronograph

Stop measuring. Pings continue, readings are preserved.

| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `service` | string | yes | Service or `service:channel` to stop |

### list_services

List all tracked services with status, last ping time, and chronograph state. Returns compact NDJSON.

**Field legend:** `s`=service, `st`=status, `ago`=seconds since last ping, `chr`=chronograph active, `msr`=measuring now.

### get_readings

Retrieve stored readings.

| Parameter | Type | Required | Default | Description |
|-----------|------|----------|---------|-------------|
| `service` | string | no | — | Filter by service |
| `limit` | integer | no | 20 | Max readings to return |

**Field legend:** `s`=service, `t`=timestamp, `r`=rate, `ag`=avg gap, `rs`=rhythm stability, `p`=pings, `w`=window secs.

### find_similar

Vector similarity search across historical readings.

| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| `rate` | number | yes | Target rate |
| `stability` | number | yes | Target rhythm stability (0-1) |
| `avg_gap` | number | yes | Target average gap (seconds) |
| `pings` | integer | yes | Target ping count |
| `service` | string | no | Filter by service |
| `limit` | integer | no | Max results (default: 5) |

## HTTP Endpoints

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/health` | Health check |
| `GET` | `/metrics` | Request counter |
| `GET` | `/ui` | TV dashboard |
| `GET` | `/api/dashboard` | Dashboard JSON data |
| `GET` | `/sse` | Server-Sent Events (tool discovery) |
| `POST` | `/mcp` | MCP JSON-RPC endpoint |
| `POST` | `/ping/{service}` | Lightweight ping (no channel) |
| `POST` | `/ping/{service}/{channel}` | Lightweight ping (with channel) |

## Environment Variables

| Variable | Description | Default |
|----------|-------------|---------|
| `SERVER_NAME` | Server name for MCP protocol | `t3133` |
| `SERVER_VERSION` | Server version | `0.1.0` |
| `MCP_TRANSPORT_MODE` | `stdio` or `http` | `stdio` |
| `HOST` | Bind address (HTTP mode) | `0.0.0.0` |
| `PORT` | Port (HTTP mode) | `3000` |
| `WORKER_THREADS` | Worker threads (0 = auto) | CPU count |
| `DATA_DIR` | Vector store data directory | `./data` |

## Deployment

### Docker

```bash
# Build
docker build -t t3133:latest .

# Run
docker run -p 3000:3000 -v t3133-data:/app/data t3133:latest
```

### Kubernetes (Helm)

```bash
# Install
helm install t3133 ./helm/t3133 -n t3133 --create-namespace

# Upgrade
helm upgrade t3133 ./helm/t3133 -n t3133

# Port-forward for local access
kubectl port-forward -n t3133 svc/t3133 3000:3000
```

The Helm chart includes:
- Persistent Volume Claim for the vector store
- Health/readiness/liveness probes
- Resource limits (100m-500m CPU, 128-256Mi memory)
- Optional autoscaling and ingress

### Docker Compose

```yaml
services:
  t3133:
    build: .
    ports:
      - "3000:3000"
    volumes:
      - t3133-data:/app/data
    environment:
      - MCP_TRANSPORT_MODE=http
    healthcheck:
      test: ["CMD", "curl", "-f", "http://localhost:3000/health"]
      interval: 30s
      timeout: 10s
      retries: 3
    restart: unless-stopped

volumes:
  t3133-data:
```

## Token Efficiency

All MCP tool responses use compact JSON with short field names and NDJSON formatting to minimize token consumption when used by AI agents. Field legends are documented in each tool's description so agents can decode them.

Example `list_services` response:
```
{"s":"checkout-api:requests","st":"active","ago":1,"chr":true,"msr":true}
{"s":"checkout-api:redis","st":"active","ago":2,"chr":true,"msr":false}
```

## Performance

- **Single binary**: statically linked Rust, no runtime dependencies
- **Ping latency**: <1ms (fire-and-forget HTTP 200)
- **Max connections**: 10,000 configured (Actix Web)
- **Vector search**: In-memory cosine similarity, sub-millisecond response

## Using with AI Agents

Connect t3133 as an MCP server and ask questions like:

- "What services are currently being tracked?"
- "What's the request rate for checkout-api:requests?"
- "Compare rhythm stability across all checkout channels"
- "Find any time a service hit 10,000 req/hr with high stability"
- "Something feels slow — which channels dropped in rate?"

The agent uses the MCP tools to query t3133 and reason about your infrastructure's tempo.

## The Name

Named after the Poljot 3133 — the legendary chronograph movement. Same principle, different scale.

## License

MIT
