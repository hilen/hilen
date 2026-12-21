#!/bin/sh
# install.sh tools <folder>
#   finds the tools hilen builds with, installs the missing ones, links them into <folder>
# install.sh install <built hl> <destination> <folder>
#   puts hl at <destination>
set -eu

fail() {
    echo "hilen: $*" >&2
    exit 1
}

as_root() {
    if [ "$(id -u)" -eq 0 ]; then
        "$@"
    elif command -v sudo >/dev/null 2>&1; then
        sudo "$@"
    else
        fail "root is needed to run: $*"
    fi
}

c23_works() {
    "$1" -std=c23 -pthread "$probe/main.c" $libraries -o "$probe/main" >/dev/null 2>&1
}

find_compiler() {
    for name in cc gcc-16 gcc-15 gcc-14 gcc clang-22 clang-21 clang-20 clang-19 clang-18 clang; do
        path=$(command -v "$name") || continue
        if c23_works "$path"; then
            echo "$path"
            return 0
        fi
    done
    return 1
}

# ICU is opened at run time for named time zones, see load_icu in std/machine.c.
has_icu() {
    /sbin/ldconfig -p 2>/dev/null | grep -q 'libicuuc\.so\.[0-9]'
}

# Every program hl starts inherits the PATH of install_hl, so a Rust build there links C++ with this compiler.
links_cxx() {
    case "$("$1" -print-file-name=libstdc++.so)" in
    /*) return 0 ;;
    *) return 1 ;;
    esac
}

install_apt() {
    as_root apt-get update
    packages="gcc clang binutils libc6-dev libicu-dev tar gzip diffutils"
    # The plain gcc of Ubuntu 24.04 is GCC 13, which does not know -std=c23.
    for name in gcc-16 gcc-15 gcc-14; do
        if apt-cache show "$name" >/dev/null 2>&1; then
            packages="$packages $name libstdc++-${name#gcc-}-dev"
            break
        fi
    done
    as_root env DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends $packages
}

install_packages() {
    if [ -e /etc/NIXOS ]; then
        fail "make install does not support NixOS"
    elif command -v apt-get >/dev/null 2>&1; then
        install_apt
    elif command -v dnf >/dev/null 2>&1; then
        as_root dnf install -y gcc clang binutils glibc-devel libstdc++-devel libatomic libicu tar gzip diffutils
    elif command -v pacman >/dev/null 2>&1; then
        as_root pacman -S --needed --noconfirm gcc clang binutils icu tar gzip diffutils
    else
        fail "install GCC 14 or newer with its C++ library, binutils, diffutils, the C library headers and ICU, then run make install again"
    fi
}

tools() {
    folder=$1
    probe=$(mktemp -d)
    trap 'rm -rf "$probe"' EXIT
    printf 'int main(void) { return 0; }\n' > "$probe/main.c"
    if [ "$(uname -s)" = Linux ]; then
        libraries=-latomic
        if ! find_compiler >/dev/null || ! links_cxx "$(find_compiler)" || ! command -v "${HILEN_CLANG:-clang}" >/dev/null || [ ! -x /usr/bin/ar ] || ! has_icu || ! command -v cmp >/dev/null; then
            install_packages
        fi
        [ -x /usr/bin/ar ] || fail "hilen needs /usr/bin/ar"
    else
        libraries=
    fi
    compiler=$(find_compiler) || fail "no C compiler knows -std=c23, install GCC 14 or newer, or on a Mac the newest Xcode command line tools"
    mkdir -p "$folder"
    ln -sfn "$compiler" "$folder/cc"
    for name in as ld cat; do
        path=$(command -v "$name") || fail "$name is missing"
        ln -sfn "$path" "$folder/$name"
    done
}

install_hl() {
    built=$1
    destination=$2
    compiler=$(readlink "$3/cc")
    mkdir -p "$(dirname "$destination")"
    rm -f "$destination"
    if [ "$compiler" = "$(command -v cc || true)" ]; then
        install -m 755 "$built" "$destination"
        return
    fi
    # hl runs cc from PATH, so a newer compiler than the system cc goes first on PATH.
    home="$(cd "$(dirname "$destination")/.." && pwd)/lib/hilen"
    mkdir -p "$home/bin"
    install -m 755 "$built" "$home/hl"
    ln -sfn "$compiler" "$home/bin/cc"
    printf '#!/bin/sh\nPATH="%s/bin:$PATH" exec "%s/hl" "$@"\n' "$home" "$home" > "$destination"
    chmod 755 "$destination"
}

case "${1:-}" in
tools)
    tools "$2"
    ;;
install)
    install_hl "$2" "$3" "$4"
    ;;
*)
    fail "usage: install.sh tools <folder> | install.sh install <built hl> <destination> <folder>"
    ;;
esac
