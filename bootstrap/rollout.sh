#!/bin/sh
# The rollback path must work even when neither compiler starts.
set -eu
export LC_ALL=C

fail() {
    echo "hl rollout: $*" >&2
    exit 1
}

restore() {
    test -x "$live.previous" || fail "no backup for $live"
    restore_file=$(mktemp "$live.restore.XXXXXXXX")
    cp -p "$live.previous" "$restore_file"
    mv -f "$restore_file" "$live"
}

action=${1:?expected check, install or rollback}
shift
if [ "$action" = rollback ]; then
    live=${1:-$(command -v hl)}
    test ! -d "$live.installing" || fail "install in progress"
    restore
    exit 0
fi
case "$action" in check|install) ;; *) fail "unknown action $action" ;; esac
candidate=${1:?missing staged compiler}
live=${2:-$(command -v hl || echo "$HOME/.local/bin/hl")}
case "$candidate" in /*) ;; *) candidate=$PWD/$candidate ;; esac
case "$live" in /*) ;; *) live=$PWD/$live ;; esac
test -x "$candidate" || fail "missing $candidate"
test ! -L "$live" || fail "use the real install path for $live"
if [ "$action" = install ] && [ -e "$live" ] && [ "$candidate" -ef "$live" ]; then
    fail "stage the compiler separately from $live"
fi
hook=${HL_EDIT_HOOK:-$HOME/dev/thing/shell/hilen/edit-hook}
test -f "$hook/hilen.lock" || fail "missing edit hook at $hook"
work=$(mktemp -d)
switched=no
locked=no
had_live=no
cleanup() {
    status=$?
    trap - EXIT HUP INT TERM
    if [ "$switched" = yes ]; then
        if [ "$had_live" = yes ]; then restore; else rm -f "$live"; fi
        echo "hl rollout: reverted $live" >&2
    fi
    if [ "$locked" = yes ]; then rmdir "$live.installing"; fi
    if [ -n "${next:-}" ]; then rm -f "$next"; fi
    rm -rf "$work"
    exit "$status"
}
next=
trap cleanup EXIT
trap 'exit 1' HUP INT TERM

probe() {
    compiler=$1
    sandbox=$(mktemp -d "$work/check.XXXXXXXX")
    project="$sandbox/thing/shell/hilen/edit-hook"
    mkdir -p "$project"
    cp "$hook"/*.hl "$hook"/hilen.toml "$hook"/hilen.lock "$hook"/patterns.txt "$project/"
    if grep -Fq '../../../../libs/regex' "$hook/hilen.toml"; then
        regex="$hook/../../../../libs/regex"
        mkdir -p "$sandbox/libs/regex/native"
        cp "$regex"/*.hl "$regex/hilen.toml" "$sandbox/libs/regex/"
        cp "$regex/native/engine.c" "$regex/native/hilen_regex.h" "$sandbox/libs/regex/native/"
    fi
    printf '%s\n' '{"cwd":".","tool_name":"exec_command","tool_input":{"cmd":"pwd"}}' |
        "$compiler" run "$project"
    status=0
    (cd "$project" && printf '%s\n' '{"cwd":".","tool_name":"apply_patch","tool_input":"*** Add File: forbidden.rs"}' |
        "$compiler" run "$project") 2>"$work/denied" || status=$?
    if [ "$status" != 2 ] || ! grep -q 'Rust is forbidden in Hilen projects' "$work/denied"; then
        cat "$work/denied" >&2
        fail "edit hook did not reject the test edit"
    fi
}

receipt() {
    for binary in "$candidate" "$live"; do
        test "$(head -c 2 "$binary")" != '#!' || fail "use standalone binaries for m1"
    done
    (cd "$hook" && sh source-key.sh .) > "$work/receipt"
    shasum -a 256 "$candidate" "$live" > "$work/hashes"
    cut -d' ' -f1 "$work/hashes" >> "$work/receipt"
}

if [ "$action" = install ]; then
    mkdir -p "${live%/*}"
    mkdir "$live.installing" || fail "install already in progress for $live"
    locked=yes
fi
"$candidate" lsp </dev/null
if [ -e "$live" ]; then
    test -x "$live" || fail "invalid live compiler"
    had_live=yes
fi
if [ "$(hostname -s)" = m1 ]; then
    # Builds on m1 run through far. Bind the builder check to both binaries and the hook.
    test -n "${HL_CHECK_RECEIPT:-}" || fail "missing far check receipt"
    receipt
    cmp "$work/receipt" "$HL_CHECK_RECEIPT" || fail "stale far check receipt"
else
    probe "$candidate"
    "$candidate" prepare-std >/dev/null
    if [ "$action" = check ] && [ -n "${HL_CHECK_RECEIPT:-}" ]; then
        receipt
        cp "$work/receipt" "$HL_CHECK_RECEIPT"
    fi
fi
echo "hl rollout: staged checks passed"
[ "$action" = install ] || exit 0

next=$(mktemp "$live.next.XXXXXXXX")
if [ "$(head -c 2 "$candidate")" = '#!' ]; then
    bundle=$(mktemp -d "${live%/*}/.hl-release.XXXXXXXX")
    mkdir "$bundle/bin"
    cp -p "$candidate" "$bundle/bin/hl"
    cp -Rp "${candidate%/*}/../lib" "$bundle/lib"
    printf '%s\n' '#!/bin/sh' 'exec "${0%/*}/'"${bundle##*/}"'/bin/hl" "$@"' > "$next"
    chmod 755 "$next"
else
    cp -p "$candidate" "$next"
fi
"$next" lsp </dev/null
if [ "$had_live" = yes ]; then
    saved=$(mktemp "$live.saved.XXXXXXXX")
    cp -p "$live" "$saved"
    mv -f "$saved" "$live.previous"
fi
switched=yes
mv -f "$next" "$live"
"$live" lsp </dev/null
if [ "$(hostname -s)" != m1 ]; then probe "$live"; fi
switched=no
echo "hl rollout: installed $live"
