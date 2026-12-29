#!/usr/bin/env bash
# Run from the repository root with Xvfb, Python 3, libXtst installed.
set -eu
mkdir -p target
SHIYE_SHOTS=$(mktemp -d "$PWD/target/workspace-test.XXXXXXXX")
export SHIYE_SHOTS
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
export XDG_DATA_HOME="$SHIYE_SHOTS/data"
mkdir -p "$XDG_DATA_HOME"
export SHIYE_SAMPLE=examples/mixed.md
for case in "${@:-workspace_ui}"; do
    cargo test --release --locked "$case" -- --ignored --nocapture
done
