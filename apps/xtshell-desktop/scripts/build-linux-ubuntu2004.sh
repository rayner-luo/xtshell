#!/usr/bin/env bash
# Build xtshell 2.0 in Ubuntu 20.04 (glibc 2.31) inside Docker.
# Host requirements: Docker access and a Rust stable toolchain already installed
# in CARGO_HOME/RUSTUP_HOME (the toolchain binaries are glibc-compatible with 20.04).
set -euo pipefail
cd "$(dirname "$0")/.."
repo_root="$(cd ../.. && pwd)"

image="${XTSHELL_UBUNTU2004_IMAGE:-xtshell-ubuntu20.04-build}"
host_cargo_home="${CARGO_HOME:-$HOME/.cargo}"
host_rustup_home="${RUSTUP_HOME:-$HOME/.rustup}"
target_dir="${XTSHELL_UBUNTU2004_TARGET:-$HOME/xtshell-ubuntu2004-target}"

if [ ! -x "$host_cargo_home/bin/rustc" ]; then
    echo "Rust toolchain not found at $host_cargo_home/bin/rustc" >&2
    exit 1
fi
if [ ! -d "$host_rustup_home/toolchains" ]; then
    echo "Rustup toolchains not found at $host_rustup_home" >&2
    exit 1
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
    -e GLIBC_MIN=2.31 \
    -e PACKAGE_FLAVOR=openKylin \
    -e HTTP_PROXY -e HTTPS_PROXY -e NO_PROXY \
    -e http_proxy -e https_proxy -e no_proxy \
    -v "$host_cargo_home:$host_cargo_home" \
    -v "$host_rustup_home:$host_rustup_home:ro" \
    -v "$repo_root:$repo_root" \
    -v "$target_dir:/xtshell-target" \
    -w "$repo_root/apps/xtshell-desktop" \
    "$image" \
    bash -lc 'set -e; export PATH="$CARGO_HOME/bin:$PATH"; rustc --version; cargo build --release --locked --bin xtshell2; bash scripts/package-linux-native.sh'

echo "Built glibc 2.31 Linux packages:"
ls -lh dist/xtshell_*.deb dist/xtshell-*.rpm
