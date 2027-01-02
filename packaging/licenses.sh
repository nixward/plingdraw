#!/bin/bash
# Writes the licences of the crates and fonts in the program to a file. The second argument is
# the system that it is compiled for, if that is not Linux.
#
# Needs cargo-about: cargo install --locked cargo-about --features cli
set -euo pipefail
out=$(realpath -m "${1:?usage: licenses.sh OUTPUT [TARGET]}")
cd "$(dirname "$0")/.."

target=${2:-x86_64-unknown-linux-gnu}
mkdir -p "$(dirname "$out")"
cargo about generate --locked --target "$target" packaging/licenses.hbs -o "$out"

# cargo-about writes a template without a name where it finds no copyright line. The licences of
# these crates are added in full below.
unnamed=$(awk '/^Used by:/ { names = "" } /^    [^ ]+ [0-9][^ ]*$/ { names = names $1 " " }
    /<copyright holders>/ { printf "%s", names }' "$out")
case $target in
    *-apple-darwin) known="block2 block2 dispatch dpi harfrust harfrust libm objc-sys objc2-app-kit
        objc2-encode objc2-foundation objc2-foundation objc2 objc2 " ;;
    *) known="dpi harfrust harfrust libm " ;;
esac
if [[ $(echo $unnamed) != $(echo $known) ]]; then
    echo "Crates without a copyright line have changed: $unnamed" >&2
    exit 1
fi

# The directory of a crate in the program.
source_of() {
    local dir
    dir=$(cargo tree --locked --edges normal --prefix none --target "$target" --format '{p}' |
        awk -v name="$1" '$1 == name { print $1 "-" substr($2, 2); exit }')
    dir=$(compgen -G "${CARGO_HOME:-$HOME/.cargo}/registry/src/*/$dir" | head -1)
    echo "${dir:?}"
}

add() {
    printf '%s\n%s\n\n' "$(printf '=%.0s' {1..80})" "$1" >> "$out"
    cat "$2" >> "$out"
    printf '\n\n' >> "$out"
}

libm=$(source_of libm)
add "Licence of libm, which dpi also contains part of" "$libm/LICENSE.txt"
# The crate only has a link to a file that is not in it. This is from its repository, where 0.5.2 and
# 0.7.0 have the same one.
add "Licence of harfrust" packaging/harfrust-LICENSE
if [[ $target == *-apple-darwin ]]; then
    # The same for these. The repository of dispatch has no licence either, only MIT in its Cargo.toml.
    add "Licence of block2, objc-sys and the objc2 crates, and of dispatch by Steven Sheldon" \
        packaging/macos/objc2-LICENSE
fi

# cargo-about misses some of these, and the copyright lines that are only in the fonts.
fonts=$(source_of epaint_default_fonts)/fonts
known="Hack-Regular.ttf NotoEmoji-Regular.ttf Ubuntu-Light.ttf emoji-icon-font.ttf "
if [[ $(cd "$fonts" && LC_ALL=C ls ./*.ttf | sed 's|^\./||' | tr '\n' ' ') != "$known" ]]; then
    echo "The fonts in egui have changed: check their licences" >&2
    exit 1
fi
add "Font: Hack" "$fonts/Hack-Regular.txt"
add "Font: Noto Emoji. Copyright 2013 Google Inc. All Rights Reserved." "$fonts/OFL.txt"
add "Font: Ubuntu Light. Copyright 2011 Canonical Ltd." "$fonts/UFL.txt"
add "Font: emoji-icon-font" "$fonts/emoji-icon-font-mit-license.txt"
