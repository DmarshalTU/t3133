#!/bin/bash
# t3133 Demo Script
# Simulates microservices with channels — showing multiple ping types
# per service (e.g., checkout-api:requests, checkout-api:redis).
#
# Usage: ./demo.sh [host]
# Default host: http://localhost:3000

HOST="${1:-http://localhost:3000}"
GREEN='\033[0;32m'
BLUE='\033[0;34m'
YELLOW='\033[0;33m'
RED='\033[0;31m'
NC='\033[0m'

log() { echo -e "${BLUE}[t3133]${NC} $1"; }
ok()  { echo -e "${GREEN}  ✓${NC} $1"; }

cleanup() {
    log "Stopping ping loops..."
    kill "${PIDS[@]}" 2>/dev/null
    log "Done."
    exit 0
}
trap cleanup SIGINT SIGTERM

PIDS=()

# ─── Health check ───
log "Checking ${HOST}/health ..."
HEALTH=$(curl -s "${HOST}/health")
if echo "$HEALTH" | grep -q "ok"; then
    ok "t3133 is running"
else
    echo -e "${RED}  ✗ t3133 not reachable at ${HOST}${NC}"
    exit 1
fi

# ─── Start ping loops (services × channels, different rhythms) ───
log "Starting ping loops..."

# checkout-api:requests — fast customer traffic (~12,000/hr)
while true; do curl -s -X POST "${HOST}/ping/checkout-api/requests" > /dev/null; sleep 0.3; done &
PIDS+=($!)
ok "checkout-api:requests  → every 0.3s  (fast customer traffic)"

# checkout-api:redis — cache events, medium (~3,600/hr)
while true; do curl -s -X POST "${HOST}/ping/checkout-api/redis" > /dev/null; sleep 1.0; done &
PIDS+=($!)
ok "checkout-api:redis     → every 1.0s  (cache events)"

# checkout-api:webhooks — slow, outbound notifications (~600/hr)
while true; do curl -s -X POST "${HOST}/ping/checkout-api/webhooks" > /dev/null; sleep 6.0; done &
PIDS+=($!)
ok "checkout-api:webhooks  → every 6.0s  (outbound hooks)"

# payment-api:requests — medium (~3,000/hr)
while true; do curl -s -X POST "${HOST}/ping/payment-api/requests" > /dev/null; sleep 1.2; done &
PIDS+=($!)
ok "payment-api:requests   → every 1.2s  (payment flow)"

# payment-api:stripe — stripe callback events (~1,200/hr)
while true; do curl -s -X POST "${HOST}/ping/payment-api/stripe" > /dev/null; sleep 3.0; done &
PIDS+=($!)
ok "payment-api:stripe     → every 3.0s  (stripe callbacks)"

# user-api (no channel — backward compatible)
while true; do curl -s -X POST "${HOST}/ping/user-api" > /dev/null; sleep 0.6; done &
PIDS+=($!)
ok "user-api               → every 0.6s  (steady, no channel)"

sleep 2

# ─── List services ───
log "Listing services..."
curl -s -X POST "${HOST}/mcp" \
    -H "Content-Type: application/json" \
    -d '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"list_services","arguments":{}}}' \
    | python3 -c "import sys,json; r=json.load(sys.stdin)['result']['content'][0]['text']; d=json.loads(r); print(d.get('text',''))" 2>/dev/null
echo ""

# ─── Set chronographs (short windows for demo) ───
log "Setting chronographs (10s window, every 30s)..."

for SVC in "checkout-api:requests" "checkout-api:redis" "checkout-api:webhooks" \
           "payment-api:requests" "payment-api:stripe" "user-api"; do
    curl -s -X POST "${HOST}/mcp" \
        -H "Content-Type: application/json" \
        -d "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"set_chronograph\",\"arguments\":{\"service\":\"${SVC}\",\"window_secs\":10,\"interval_secs\":30}}}" > /dev/null
    ok "${SVC}"
done

# ─── Wait for first readings ───
log "Waiting 12s for first measurement window to close..."
sleep 12

# ─── Get readings ───
log "Fetching readings..."
curl -s -X POST "${HOST}/mcp" \
    -H "Content-Type: application/json" \
    -d '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"get_readings","arguments":{"limit":12}}}' \
    | python3 -c "
import sys, json
r = json.load(sys.stdin)['result']['content'][0]['text']
d = json.loads(r)
ndjson = d.get('d','')
if ndjson:
    for line in ndjson.strip().split('\n'):
        rec = json.loads(line)
        print(f\"  {rec['s']:28s}  rate={rec['r']:>10.1f}  gap={rec['ag']:.4f}s  stability={rec['rs']:.3f}  pings={rec['p']}\")
else:
    print('  No readings yet — wait for next window')
" 2>/dev/null
echo ""

# ─── Dashboard ───
echo -e "${YELLOW}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}"
echo -e "${YELLOW}  TV Dashboard:  ${HOST}/ui${NC}"
echo -e "${YELLOW}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}"
echo ""
log "Pings running in background. Press Ctrl+C to stop."
log "Readings will appear every 30s. Open the dashboard to watch live."
echo ""

# ─── Keep running, show readings every 30s ───
while true; do
    sleep 30
    log "$(date +%H:%M:%S) — Latest readings:"
    curl -s -X POST "${HOST}/mcp" \
        -H "Content-Type: application/json" \
        -d '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"get_readings","arguments":{"limit":12}}}' \
        | python3 -c "
import sys, json
r = json.load(sys.stdin)['result']['content'][0]['text']
d = json.loads(r)
ndjson = d.get('d','')
if ndjson:
    for line in ndjson.strip().split('\n'):
        rec = json.loads(line)
        print(f\"  {rec['s']:28s}  r={rec['r']:>9.1f}/hr  gap={rec['ag']:.3f}s  rs={rec['rs']:.3f}  p={rec['p']}\")
" 2>/dev/null
    echo ""
done
