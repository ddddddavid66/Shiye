#!/usr/bin/env bash
# Run from the repository root with Xvfb, Python 3, libXtst and Pi installed.
set -eu
export SHIYE_SHOTS=$(mktemp -d)
echo "Test directory: $SHIYE_SHOTS"
export GDK_BACKEND=x11 GSK_RENDERER=cairo GDK_DISABLE=gl,vulkan GTK_A11Y=none
export XDG_RUNTIME_DIR="$SHIYE_SHOTS"
Xvfb -displayfd 3 -screen 0 1500x1000x24 -nolisten tcp 3>"$SHIYE_SHOTS/id" &
pid=$!
trap 'kill "$pid" ${server:-} 2>/dev/null || true' EXIT
for i in {1..50}; do
    if test -s "$SHIYE_SHOTS/id"; then break; fi
    sleep 0.1
done
test -s "$SHIYE_SHOTS/id"
export DISPLAY=":$(cat "$SHIYE_SHOTS/id")"
export SHIYE_ISOLATED_DISPLAY="$DISPLAY"
export PI_CODING_AGENT_DIR="$SHIYE_SHOTS/pi" NO_PROXY=127.0.0.1,localhost no_proxy=127.0.0.1,localhost
python3 tests/chat_fixture.py &
server=$!
for i in {1..50}; do
    if test -s "$PI_CODING_AGENT_DIR/settings.json"; then break; fi
    sleep 0.1
done
test -s "$PI_CODING_AGENT_DIR/settings.json"
cargo test --release --locked side_chat -- --ignored --nocapture
