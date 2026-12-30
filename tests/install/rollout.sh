#!/bin/sh
set -eu
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
live="$work/hl"
export TEST_HL=${1:-$(command -v hl)}
export TEST_LIVE="$live"
export HL_EDIT_HOOK="$PWD/../thing/shell/hilen/edit-hook"
mkdir -p "$work/stage/bin" "$work/stage/lib"
printf '%s\n' '#!/bin/sh' 'exit 1' > "$live"
chmod +x "$live"
cp -p "$live" "$work/original"
cat > "$work/stage/bin/hl" <<'SCRIPT'
#!/bin/sh
if [ "$1" = run ] && [ "${FAIL_HOOK:-}" = yes ]; then exit 1; fi
if [ "${FAIL_LIVE:-}" = yes ] && ! cmp -s "$TEST_ORIGINAL" "$TEST_LIVE"; then exit 1; fi
exec "$TEST_HL" "$@"
SCRIPT
chmod +x "$work/stage/bin/hl"
export TEST_ORIGINAL="$work/original"
if FAIL_HOOK=yes sh bootstrap/rollout.sh install "$work/stage/bin/hl" "$live"; then exit 1; fi
cmp "$work/original" "$live"
test ! -e "$live.previous"
sh bootstrap/rollout.sh install "$work/stage/bin/hl" "$live"
cmp "$work/original" "$live.previous"
sh bootstrap/rollout.sh rollback "$live"
cmp "$work/original" "$live"
if FAIL_LIVE=yes sh bootstrap/rollout.sh install "$work/stage/bin/hl" "$live" > "$work/failure" 2>&1; then exit 1; fi
grep "hl rollout: reverted" "$work/failure"
cmp "$work/original" "$live"
