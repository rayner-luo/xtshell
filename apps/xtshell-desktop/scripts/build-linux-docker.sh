#!/usr/bin/env bash
# Build the standard Linux packages locally with Docker (Ubuntu 20.04, glibc 2.31).
#
# On an x86_64 Linux/WSL host this builds both amd64 and arm64 packages:
#   xtshell_<version>_amd64.deb / xtshell_<version>_arm64.deb
#   xtshell-<version>-1.x86_64.rpm / xtshell-<version>-1.aarch64.rpm
# On an arm64 host it builds the native arm64 packages.
set -euo pipefail
cd "$(dirname "$0")/.."

case "$(uname -m)" in
    x86_64|amd64)
        bash scripts/build-linux-ubuntu2004.sh
        bash scripts/build-linux-ubuntu2004-arm64.sh
        ;;
    aarch64|arm64)
        bash scripts/build-linux-ubuntu2004.sh
        ;;
    *)
        echo "Unsupported host architecture: $(uname -m); need x86_64 or arm64 host with Docker" >&2
        exit 1
        ;;
esac

echo "Linux packages built with glibc 2.31 baseline:"
ls -lh dist/xtshell_*.deb dist/xtshell-*.rpm
