#!/usr/bin/env bash
# Cross-build and package the Windows portable zip for xtshell 2.0.
# Requires cargo-xwin + LLVM (llvm-rc) in PATH; see AGENTS.md.
set -euo pipefail
cd "$(dirname "$0")/.."
if [ "${XTSHELL_SKIP_BUILD:-0}" != "1" ]; then
    cargo xwin build --release --target x86_64-pc-windows-msvc
fi
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
outdir="dist"
mkdir -p "$outdir"
pkgdir=$(mktemp -d)
trap 'rm -rf "$pkgdir"' EXIT
cp target/x86_64-pc-windows-msvc/release/xtshell2.exe "$pkgdir/"
cp README.md "$pkgdir/README.txt"
cp ../../LICENSE "$pkgdir/LICENSE"
if command -v zip >/dev/null 2>&1; then
    artifact="$outdir/xtshell2-${version}-windows-x64.zip"
    (cd "$pkgdir" && zip -qr "$OLDPWD/$artifact" .)
else
    artifact="$outdir/xtshell2-${version}-windows-x64.tar.gz"
    tar -czf "$artifact" -C "$pkgdir" .
fi
echo "Packaged: $artifact"
