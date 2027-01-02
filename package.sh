#!/bin/sh
# Builds the game so that it also starts on Linux systems older than this one, and packs
# it with what it needs into target/kologang-linux.tar.gz. Needs zig, whose linker knows
# the older versions of glibc.
set -eu
cd "$(dirname "$0")"

# The oldest glibc it is to start with: 2.31 is that of Linux Mint 20, Ubuntu 20.04 and Debian 11
export GLIBC="${GLIBC:-2.31}"
out="$PWD/target/package"
mkdir -p "$out"

# zig as the C compiler and linker. (It has other names for targets than cargo passes on)
cat > "$out/cc" <<'CC'
#!/bin/bash
args=()
for arg in "$@"; do
    case "$arg" in
        --target=*) ;;
        *) args+=("$arg") ;;
    esac
done
exec zig cc -target "x86_64-linux-gnu.$GLIBC" "${args[@]}"
CC
chmod +x "$out/cc"

export CC_x86_64_unknown_linux_gnu="$out/cc"
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER="$out/cc"
export PKG_CONFIG_ALLOW_CROSS=1
# (the libraries of this system may want a newer glibc, but the other one has its own)
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS="-C link-arg=-Wl,--allow-shlib-undefined -C strip=symbols"
cargo build --release --target x86_64-unknown-linux-gnu --target-dir "$out/build"

rm -rf "$out/kologang"
mkdir "$out/kologang"
cp "$out/build/x86_64-unknown-linux-gnu/release/kologang" "$out/kologang/"
cp -r assets "$out/kologang/"
rm -rf "$out/kologang/assets/models/originals"
tar -czf target/kologang-linux.tar.gz -C "$out" kologang
ls -lh target/kologang-linux.tar.gz
