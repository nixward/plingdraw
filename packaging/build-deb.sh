#!/bin/bash
# Builds target/debian/plingdraw_<version>_amd64.deb.
#
# The program is compiled in a Debian 11 container, as one compiled on the host needs a glibc
# at least as new as the host's. This one runs on Ubuntu 22.04 and later. Needs Docker, and
# cargo-about for licenses.sh.
set -euo pipefail
umask 022
cd "$(dirname "$0")/.."

rust=$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)
image=rust:$rust-bullseye
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
maintainer=${DEB_MAINTAINER:-plingdraw <plingdraw@localhost>}
build=target/deb-build
root=$build/root
# Debian puts 0.1.0~rc.1 before 0.1.0, but 0.1.0-rc.1 after it. The name of the file keeps the "-",
# as GitHub changes "~" in names.
deb_version=${version/-/\~}
deb=target/debian/plingdraw_${version}_amd64.deb

mkdir -p "$build/cargo" target/debian
packaging/licenses.sh "$build/third-party-licenses.txt"
# RUSTUP_TOOLCHAIN stops rustup from downloading the components in rust-toolchain.toml.
docker run --rm --user "$(id -u):$(id -g)" \
    -v "$PWD:/src:ro" -v "$PWD/$build:/build" -w /src \
    -e CARGO_HOME=/build/cargo -e CARGO_TARGET_DIR=/build/target \
    -e RUSTUP_TOOLCHAIN="$rust" \
    "$image" sh -ec '
        cargo build --release --locked
        cargo tree --locked --edges normal --prefix none --target x86_64-unknown-linux-gnu \
            --format "{p}: {l}" | sed "s/ (proc-macro)//; s/ (\*)$//; s| (/src)||" | sort -u > /build/crates.txt
    '

rm -rf "$root"
install -Dm755 "$build/target/release/plingdraw" "$root/usr/bin/plingdraw"
strip "$root/usr/bin/plingdraw"
install -Dm644 packaging/plingdraw.desktop -t "$root/usr/share/applications"
install -Dm644 packaging/plingdraw.xml -t "$root/usr/share/mime/packages"
install -Dm644 packaging/plingdraw.svg -t "$root/usr/share/icons/hicolor/scalable/apps"
install -Dm644 packaging/io.github.nixward.plingdraw.metainfo.xml -t "$root/usr/share/metainfo"
install -d "$root/usr/share/doc/plingdraw" "$root/usr/share/man/man1" "$root/DEBIAN"
gzip -9nc packaging/plingdraw.1 > "$root/usr/share/man/man1/plingdraw.1.gz"
gzip -9nc CHANGELOG.md > "$root/usr/share/doc/plingdraw/changelog.gz"
install -m644 LICENSE NOTICE "$build/third-party-licenses.txt" -t "$root/usr/share/doc/plingdraw"
{
    echo "plingdraw is licensed under Apache-2.0, and comes with the LICENSE and NOTICE files in this directory."
    echo "The Apache licence is in /usr/share/common-licenses/Apache-2.0."
    echo
    echo "The pictures in the toolbox are from RISC OS 5.30, by RISC OS Open Ltd,"
    echo "which is licensed under Apache-2.0."
    echo
    echo "The licences of the Rust crates and fonts in the program are in"
    echo "third-party-licenses.txt in this directory. These are the crates:"
    echo
    grep -v '^plingdraw ' "$build/crates.txt"
} > "$root/usr/share/doc/plingdraw/copyright"

# libdbus-1-3 is for the windows that ask for files, which are missing without it.
#
# Apart from libc6 and libgcc-s1, the libraries are loaded while the program runs, so
# dpkg-shlibdeps cannot find them.
cat > "$root/DEBIAN/control" <<CONTROL
Package: plingdraw
Version: $deb_version
Architecture: amd64
Maintainer: $maintainer
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Depends: libc6 (>= 2.31), libgcc-s1, libdbus-1-3, libegl1, libgl1, libx11-6, libx11-xcb1, libxcb1, libxcursor1, libxi6, libxkbcommon0, libxkbcommon-x11-0, libxrender1
Recommends: fonts-dejavu-core, fonts-urw-base35, xdg-desktop-portal, xdg-desktop-portal-gtk | xdg-desktop-portal-backend | zenity
Section: graphics
Priority: optional
Description: vector drawing editor for RISC OS DrawFiles
 Opens, edits and saves the drawings made by !Draw on RISC OS. It can also insert
 sprites, JPEGs and text files, print, and export drawings as PNG, SVG, PDF and
 PostScript.
 .
 Lines, curves, rectangles, ellipses and text can be added. Objects can be
 selected, moved, scaled, rotated and styled, and the points of paths edited.
 .
 This is an early version.
CONTROL

dpkg-deb --root-owner-group --build "$root" "$deb"
