#!/usr/bin/env bash
# Build and package a portable Linux x86_64/aarch64 tarball for xtshell 2.0.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release --bin xtshell2
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
arch=$(uname -m)
outdir="dist"
pkgdir=$(mktemp -d)
trap 'rm -rf "$pkgdir"' EXIT
install -Dm755 target/release/xtshell2 "$pkgdir/xtshell2"
install -Dm644 ../../src-tauri/icons/icon.png "$pkgdir/xtshell2.png"
install -Dm644 packaging/xtshell2.desktop "$pkgdir/xtshell2.desktop"
install -Dm644 README.md "$pkgdir/README.md"
install -Dm644 ../../LICENSE "$pkgdir/LICENSE"
mkdir -p "$outdir"
artifact="$outdir/xtshell2-${version}-linux-${arch}.tar.gz"
tar -czf "$artifact" -C "$pkgdir" .
echo "Packaged: $artifact"
