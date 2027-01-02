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

# Every program hl starts inherits the PATH of install_hl, so a Rust build there links C++ with this compiler.
links_cxx() {
    case "$("$1" -print-file-name=libstdc++.so)" in
    /*) return 0 ;;
    *) return 1 ;;
    esac
}

install_apt() {
    as_root apt-get update
    packages="gcc clang binutils libc6-dev tar gzip diffutils"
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
        as_root dnf install -y gcc clang binutils glibc-devel libstdc++-devel libatomic tar gzip diffutils
    elif command -v pacman >/dev/null 2>&1; then
        as_root pacman -S --needed --noconfirm gcc clang binutils tar gzip diffutils
    else
        fail "install GCC 14 or newer with its C++ library, binutils, diffutils, the C library headers, then run make install again"
    fi
}

tools() {
    folder=$1
    probe=$(mktemp -d)
    trap 'rm -rf "$probe"' EXIT
    printf 'int main(void) { return 0; }\n' > "$probe/main.c"
    if [ "$(uname -s)" = Linux ]; then
        libraries=-latomic
        if ! find_compiler >/dev/null || ! links_cxx "$(find_compiler)" || ! command -v "${HILEN_CLANG:-clang}" >/dev/null || ! command -v ar >/dev/null || ! command -v cmp >/dev/null; then
            install_packages
        fi
        command -v ar >/dev/null || fail "hilen needs ar"
    else
        libraries=
    fi
    compiler=$(find_compiler) || fail "no C compiler knows -std=c23, install GCC 14 or newer, or on a Mac the newest Xcode command line tools"
    mkdir -p "$folder"
    ln -sfn "$compiler" "$folder/cc"
    clang=$(command -v "${HILEN_CLANG:-clang}") || fail "clang is required for portable libraries"
    ln -sfn "$clang" "$folder/clang"
    for name in ar as ld cat; do
        path=$(command -v "$name") || fail "$name is missing"
        ln -sfn "$path" "$folder/$name"
    done
}

install_hl() {
    built=$1
    destination=$2
    compiler=$(readlink "$3/cc")
    mkdir -p "$(dirname "$destination")"
    home="$(cd "$(dirname "$destination")/.." && pwd)/lib/hilen"
    graphics=${4:-}
    if [ -d "$graphics" ]; then
        for name in window gpu; do
            test -s "$graphics/libhilen_$name.a" || fail "missing $graphics/libhilen_$name.a"
        done
        if [ ! -s "$graphics/libhilen_ui.a" ]; then
            test "$(uname -sm)" = "Darwin arm64" && test -s "$graphics/libhilen_media.a" ||
                fail "missing the UI or media runtime in $graphics"
        fi
        if [ "$(uname -s)" = Linux ]; then
            cairo=$("$compiler" -print-file-name=libcairo.so.2)
            if [ ! -f "$cairo" ]; then
                cairo="$(pkg-config --variable=libdir cairo 2>/dev/null || true)/libcairo.so.2"
            fi
            test -f "$cairo" || fail "Linux graphics needs the Cairo runtime, libcairo.so.2"
        fi
        mkdir -p "$home/graphics"
        for file in "$graphics"/libhilen_*.a "$graphics"/*-LICENSE.txt; do
            if [ -f "$file" ]; then install -m 644 "$file" "$home/graphics/"; fi
        done
        if [ "$(uname -s)" = Linux ]; then
            ln -sfn "$cairo" "$home/graphics/libcairo.so.2"
            for package in x11 xext xscrnsaver xcursor xfixes xi xrandr xrender wayland-client wayland-cursor wayland-egl xkbcommon vulkan; do
                directory=$(pkg-config --variable=libdir "$package" 2>/dev/null || true)
                case "$directory" in
                    /nix/store/*) printf '%s\n' "$directory" ;;
                esac
            done | sort -u > "$home/graphics/loader-paths"
        fi
    fi
    if [ "$compiler" = "$(command -v cc || true)" ] && [ ! -d "$home/graphics" ]; then
        rm -f "$destination"
        install -m 755 "$built" "$destination"
        return
    fi
    mkdir -p "$home/bin"
    install -m 755 "$built" "$home/hl"
    if [ "$compiler" != "$(command -v cc || true)" ]; then
        ln -sfn "$compiler" "$home/bin/cc"
    elif [ -L "$home/bin/cc" ]; then
        rm -f "$home/bin/cc"
    fi
    rm -f "$destination"
    cat > "$destination" <<'EOF'
#!/bin/sh
root=$(CDPATH= cd -- "${0%/*}/../lib/hilen" && pwd -P) || exit 1
if [ -z "${HILEN_GRAPHICS_RUNTIME:-}" ] && [ -d "$root/graphics" ]; then
    export HILEN_GRAPHICS_RUNTIME="$root/graphics"
fi
if [ -x "$root/bin/cc" ]; then PATH="$root/bin:$PATH"; fi
exec "$root/hl" "$@"
EOF
    chmod 755 "$destination"
}

case "${1:-}" in
tools)
    tools "$2"
    ;;
install)
    if [ "$(uname -sm)" = "Darwin arm64" ] && [ -e "$3" ]; then
        fail "use make install to replace an installed compiler"
    fi
    install_hl "$2" "$3" "$4" "${5:-}"
    ;;
*)
    fail "usage: install.sh tools <folder> | install.sh install <built hl> <destination> <folder>"
    ;;
esac
