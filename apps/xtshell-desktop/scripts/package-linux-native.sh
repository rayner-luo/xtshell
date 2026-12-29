#!/usr/bin/env bash
# Build .deb and .rpm installers for xtshell 2.0 from the existing release binary.
# Usage: scripts/package-linux-native.sh [version] [arch]
# Requires dpkg-deb and rpmbuild.
set -euo pipefail
cd "$(dirname "$0")/.."

version="${1:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}"
machine="${2:-$(uname -m)}"
glibc_min="${GLIBC_MIN:-}"
if [ -z "$glibc_min" ]; then
    glibc_min="$(getconf GNU_LIBC_VERSION 2>/dev/null | awk '{print $2}')"
fi
if [ -z "$glibc_min" ]; then
    glibc_min="2.35"
fi
case "$glibc_min" in
    [0-9]*.[0-9]*) ;;
    *) echo "Invalid GLIBC_MIN: $glibc_min (expected major.minor)" >&2; exit 1 ;;
esac
flavor="${PACKAGE_FLAVOR:-}"
flavor_suffix=""
if [ -n "$flavor" ]; then
    case "$flavor" in
        *[!A-Za-z0-9._-]*) echo "Invalid PACKAGE_FLAVOR: $flavor" >&2; exit 1 ;;
    esac
    flavor_suffix="-${flavor}"
fi
case "$machine" in
    x86_64|amd64) deb_arch=amd64; rpm_arch=x86_64 ;;
    aarch64|arm64) deb_arch=arm64; rpm_arch=aarch64 ;;
    *) echo "Unsupported architecture: $machine" >&2; exit 1 ;;
esac

target_dir="${CARGO_TARGET_DIR:-target}"
if [ -n "${TARGET_TRIPLE:-${CARGO_BUILD_TARGET:-}}" ]; then
    target_dir="$target_dir/${TARGET_TRIPLE:-${CARGO_BUILD_TARGET:-}}"
fi
binary="$target_dir/release/xtshell2"
if [ ! -x "$binary" ]; then
    echo "Missing $binary; run cargo build --release --bin xtshell2 first" >&2
    exit 1
fi
binary="$(cd "$(dirname "$binary")" && pwd)/$(basename "$binary")"

outdir="dist"
mkdir -p "$outdir"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# ---------- .deb ----------
deb_root="$work/deb"
install -Dm755 "$binary" "$deb_root/usr/bin/xtshell2"
install -Dm644 packaging/xtshell2.desktop "$deb_root/usr/share/applications/xtshell2.desktop"
install -Dm644 ../../src-tauri/icons/icon.png "$deb_root/usr/share/icons/hicolor/256x256/apps/xtshell2.png"
install -Dm644 README.md "$deb_root/usr/share/doc/xtshell2/README.md"
install -Dm644 ../../LICENSE "$deb_root/usr/share/doc/xtshell2/LICENSE"
mkdir -p "$deb_root/DEBIAN"
installed_size=$(du -sk "$deb_root" | cut -f1)
cat > "$deb_root/DEBIAN/control" <<EOF
Package: xtshell2
Version: $version
Section: net
Priority: optional
Architecture: $deb_arch
Maintainer: rayner-luo <rayner-luo@users.noreply.github.com>
Installed-Size: $installed_size
Depends: libc6 (>= ${glibc_min}), libgcc-s1
Description: xtshell 2.0 native terminal manager
 Native SSH/Telnet/Serial terminal manager built with egui.
EOF
if ! command -v dpkg-deb >/dev/null 2>&1; then echo 'dpkg-deb is required' >&2; exit 1; fi
deb_file="xtshell_${version}${flavor_suffix}_${deb_arch}.deb"
dpkg-deb --root-owner-group --build "$deb_root" "$outdir/$deb_file" >/dev/null
echo "Packaged: $outdir/$deb_file"

# ---------- .rpm ----------
if ! command -v rpmbuild >/dev/null 2>&1; then
    echo 'rpmbuild is required to build the .rpm; install the rpm package first' >&2
    exit 1
fi
rpm_top="$work/rpmbuild"
mkdir -p "$rpm_top/BUILD" "$rpm_top/BUILDROOT" "$rpm_top/RPMS" "$rpm_top/SOURCES" "$rpm_top/SPECS" "$rpm_top/SRPMS"
spec="$rpm_top/SPECS/xtshell2.spec"
cat > "$spec" <<EOF
Name: xtshell2
Version: $version
Release: 1
Summary: xtshell 2.0 native terminal manager
License: MIT
AutoReqProv: no

%description
Native SSH/Telnet/Serial terminal manager built with egui.

%install
rm -rf %{buildroot}
install -Dm755 "$binary" %{buildroot}/usr/bin/xtshell2
install -Dm644 "$PWD/packaging/xtshell2.desktop" %{buildroot}/usr/share/applications/xtshell2.desktop
install -Dm644 "$PWD/../../src-tauri/icons/icon.png" %{buildroot}/usr/share/icons/hicolor/256x256/apps/xtshell2.png
install -Dm644 "$PWD/README.md" %{buildroot}/usr/share/doc/xtshell2/README.md
install -Dm644 "$PWD/../../LICENSE" %{buildroot}/usr/share/doc/xtshell2/LICENSE

%files
/usr/bin/xtshell2
/usr/share/applications/xtshell2.desktop
/usr/share/icons/hicolor/256x256/apps/xtshell2.png
/usr/share/doc/xtshell2/README.md
/usr/share/doc/xtshell2/LICENSE
EOF
rpmbuild --define "_topdir $rpm_top" --target "$rpm_arch" -bb "$spec" >/dev/null
rpm_file=$(find "$rpm_top/RPMS" -maxdepth 2 -name '*.rpm' -print -quit)
if [ -z "$rpm_file" ]; then echo 'rpmbuild did not produce an rpm' >&2; exit 1; fi
rpm_out="xtshell-${version}${flavor_suffix}-1.${rpm_arch}.rpm"
cp -f "$rpm_file" "$outdir/$rpm_out"
echo "Packaged: $outdir/$rpm_out"
