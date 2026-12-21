#!/bin/sh
# Runs make install in a fresh container of each Linux family, then builds and runs a program with the installed hl.
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
logs=$(mktemp -d)
trap 'rm -rf "$logs"' EXIT

check() {
    name=$1
    image=$2
    setup=$3
    if docker run --rm -v "$root:/src:ro" "$image" sh -c "
        set -e
        $setup
        cp -R /src /work
        rm -rf /work/target
        cd /work
        make install
        /root/.local/bin/hl run tests/install/hello.hl | grep -qx 'hello world'
        # Every program hl starts finds this cc first, and a Rust build links C++ with it.
        printf 'int main(void) { return 0; }\n' > /tmp/main.c
        PATH=/root/.local/lib/hilen/bin:\$PATH cc /tmp/main.c -lstdc++ -o /tmp/main
    " > "$logs/$name" 2>&1; then
        echo "ok $name"
    else
        echo "failed $name"
        tail -n 40 "$logs/$name"
        return 1
    fi
}

# Ubuntu 24.04 with build-essential has GCC 13 as cc, which does not know -std=c23.
check ubuntu ubuntu:24.04 'apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y gcc make' &
ubuntu=$!
check debian debian:trixie 'apt-get update && apt-get install -y make' &
debian=$!
check fedora fedora:latest 'dnf install -y make' &
fedora=$!
check arch archlinux:latest 'pacman -Sy --noconfirm make' &
arch=$!

status=0
for job in $ubuntu $debian $fedora $arch; do
    wait "$job" || status=1
done
exit $status
