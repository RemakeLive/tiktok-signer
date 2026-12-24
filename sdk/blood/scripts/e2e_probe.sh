#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
binary="${1:-./ttl-blood-demo}"
server_log="${TMPDIR:-/tmp}/ttl-blood-ws-server.log"
client_log="${TMPDIR:-/tmp}/ttl-blood-ws-client.log"
rm -f "$server_log" "$client_log"

python3 scripts/ws_probe_server.py >"$server_log" 2>&1 &
server_pid=$!
cleanup() {
    kill "$server_pid" 2>/dev/null || true
}
trap cleanup EXIT HUP INT TERM

i=0
while ! grep -q '^ready$' "$server_log" 2>/dev/null; do
    i=$((i + 1))
    if [ "$i" -gt 100 ]; then
        echo "probe server did not start" >&2
        exit 1
    fi
    sleep 0.05
done

TTL_WS_URL='ws://127.0.0.1:18081/webcast/im/push/v2/' \
TTL_COOKIES='ttwid=probe-only' \
TTL_USER_AGENT='blood-probe-test' \
TTL_ALLOW_INSECURE=1 \
TTL_ROOM=7300000000000000001 \
TTL_PROBE_TIMEOUT_MS=5000 \
LD_LIBRARY_PATH="$PWD/native${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" \
"$binary" probe >"$client_log" 2>&1
client_rc=$?

cat "$client_log"
wait "$server_pid"
server_rc=$?
cat "$server_log"
[ "$client_rc" -eq 0 ] && [ "$server_rc" -eq 0 ]
