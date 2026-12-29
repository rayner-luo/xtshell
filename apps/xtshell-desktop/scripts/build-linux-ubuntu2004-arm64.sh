#!/usr/bin/env bash
# Cross-compile xtshell 2.0 for aarch64 Linux (Kylin V10 / Ubuntu 20.04 class,
# glibc 2.31) inside an Ubuntu 20.04 container on an x86_64 Linux/WSL host.
# Host requirements: Docker access and Rustup (an x86_64 stable toolchain).
set -euo pipefail
cd "$(dirname "$0")/.."
repo_root="$(cd ../.. && pwd)"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
target="aarch64-unknown-linux-gnu"

image="${XTSHELL_UBUNTU2004_IMAGE:-xtshell-ubuntu20.04-build}"
host_cargo_home="${CARGO_HOME:-$HOME/.cargo}"
host_rustup_home="${RUSTUP_HOME:-$HOME/.rustup}"
target_dir="${XTSHELL_UBUNTU2004_ARM64_TARGET:-$HOME/xtshell-ubuntu2004-arm64-target}"

if [ ! -x "$host_cargo_home/bin/rustc" ]; then
    echo "Rust toolchain not found at $host_cargo_home/bin/rustc" >&2
    exit 1
fi
if [ ! -d "$host_rustup_home/toolchains" ]; then
    echo "Rustup toolchains not found at $host_rustup_home" >&2
    exit 1
fi
if ! "$host_cargo_home/bin/rustup" target list --installed 2>/dev/null | grep -qx "$target"; then
    echo "Installing Rust target $target..."
    "$host_cargo_home/bin/rustup" target add "$target"
fi

docker_build_args=()
for name in HTTP_PROXY HTTPS_PROXY NO_PROXY http_proxy https_proxy no_proxy; do
    if [ -n "${!name:-}" ]; then
        docker_build_args+=(--build-arg "$name=${!name}")
    fi
done

docker build --network host "${docker_build_args[@]}" \
    -f scripts/ubuntu20.04.Dockerfile -t "$image" .

mkdir -p dist "$target_dir"
docker run --rm --network host \
    -u "$(id -u):$(id -g)" \
    -e HOME="$HOME" \
    -e CARGO_HOME="$host_cargo_home" \
    -e RUSTUP_HOME="$host_rustup_home" \
    -e CARGO_TARGET_DIR=/xtshell-target \
    -e TARGET_TRIPLE="$target" \
    -e GLIBC_MIN=2.31 \
    -e PACKAGE_FLAVOR=openKylin \
    -e VERSION="$version" \
    -e AWS_LC_SYS_PREBUILT_NASM=0 \
    -e CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc \
    -e CXX_aarch64_unknown_linux_gnu=aarch64-linux-gnu-g++ \
    -e AR_aarch64_unknown_linux_gnu=aarch64-linux-gnu-ar \
    -e CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
    -e CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_AR=aarch64-linux-gnu-ar \
    -e HTTP_PROXY -e HTTPS_PROXY -e NO_PROXY \
    -e http_proxy -e https_proxy -e no_proxy \
    -v "$host_cargo_home:$host_cargo_home" \
    -v "$host_rustup_home:$host_rustup_home:ro" \
    -v "$repo_root:$repo_root" \
    -v "$target_dir:/xtshell-target" \
    -w "$repo_root/apps/xtshell-desktop" \
    "$image" \
    bash -lc 'set -e; export PATH="$CARGO_HOME/bin:$PATH"; rustc --version; cargo build --release --locked --target aarch64-unknown-linux-gnu --bin xtshell2; bash scripts/package-linux-native.sh "$VERSION" aarch64'

echo "Built ARM64 glibc 2.31 Linux packages:"
ls -lh dist/xtshell_*_arm64.deb dist/xtshell-*-1.aarch64.rpm
