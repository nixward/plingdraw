# plingdraw

A vector drawing program for Linux, Windows and macOS that opens, edits and saves the drawings of `!Draw`, the drawing program of RISC OS.
It works like `!Draw`, with the keys and menus of current programs.

![A drawing of a house on a hill, with the roof selected](docs/screenshot.png)

- **Draw** lines, curves, rectangles, ellipses and text, and edit the points of paths.
- **Change** objects: move, scale, rotate, style, group, align, interpolate and grade them.
- **Open and insert** DrawFiles, sprites, JPEGs and text files.
- **Save** DrawFiles that `!Draw` can open, and **export** PNG, SVG, PDF and PostScript.
- **Recover** changes that were not saved if the program stops.

This is an early version. It has been tested mostly without a window, so keep copies of drawings that matter.

## Install

There is no download yet. You can build a package for 64-bit Intel and AMD computers with Ubuntu 22.04 or later. This
needs Docker and [cargo-about](https://github.com/EmbarkStudios/cargo-about):

```sh
cargo install --locked cargo-about --features cli
packaging/build-deb.sh
sudo apt install ./target/debian/plingdraw_*_amd64.deb
```

Or build only the program, with Rust 1.93 or later, and run it:

```sh
cargo run --release -- drawing.aff
```

It needs X11, or XWayland on a Wayland desktop. Drawings look best with the fonts that stand in for those of RISC OS:
`sudo apt install fonts-urw-base35 fonts-dejavu-core`.

### Windows

`cargo run --release` works there too. CI also makes a program that runs without being installed, `plingdraw-windows`. It
has not been tried on a real computer yet, and differs from Linux in these ways:

- Windows may warn about the program the first time, as it is not signed. More info, then Run anyway, starts it.
- Print opens the page in the program that shows PDFs, to print it from there.
- Times New Roman, Arial, Courier New and Symbol stand in for the fonts of RISC OS. Text in NewHall or Selwyn is drawn in
  the system font, unless the [URW fonts](https://github.com/ArtifexSoftware/urw-base35-fonts) are installed.
- Files are opened from the program or dropped on its window, as nothing tells Windows about DrawFiles.

### macOS

`cargo run --release` works there too, and [build-app.sh](packaging/macos/build-app.sh) makes an application, which CI does
as `plingdraw-macos`. It has not been tried on a real Mac yet. The first time, macOS has to be told to open it, in
System Settings under Privacy & Security, unless it was signed with a developer account.

- Cmd takes the place of Ctrl in the keys.
- Print opens the page in Preview, to print it from there.
- Times New Roman, Arial and Courier New stand in for the fonts of RISC OS. Text in NewHall, Selwyn or Sidney may be drawn in
  the system font, unless the [URW fonts](https://github.com/ArtifexSoftware/urw-base35-fonts) are installed.
- Files open from the Finder. Those that end in `,aff` have to be dropped on the icon of the application.

## Use

Click an object to select it, and drag it or its handles. Shift with a click adds to the selection, and a double-click
selects what is below. The right button opens a menu about the object at the pointer, where Edit points is for paths. Ctrl
and the wheel zoom, and a drag with the middle button moves the view. The status bar says what to do next, and the menus
show the keys.

## Development

```sh
cargo test
```

Tests that need files from RISC OS are shown as ignored where those are missing.

| Document | What is in it |
|---|---|
| [CHANGELOG.md](CHANGELOG.md) | What changed in each version |
| [docs/development.md](docs/development.md) | How it was made, how it differs from `!Draw`, and what has been checked |
| [docs/fixes.md](docs/fixes.md) and [docs/quirks.md](docs/quirks.md) | Each difference from `!Draw`, and each oddity that is copied |
| [docs/re-draw-binary.md](docs/re-draw-binary.md) | How `!Draw` works |
| [docs/re-resources-and-formats.md](docs/re-resources-and-formats.md) | Its files, and the DrawFile format |
| [docs/proposal-f64.md](docs/proposal-f64.md) | An idea for later: more exact coordinates and a new file format |
| [docs/proposal-wayland.md](docs/proposal-wayland.md) | An idea for later: running on Wayland without XWayland |

## Licence

Apache-2.0: see [LICENSE](LICENSE). Much of this program is a port of `!Draw`, which RISC OS Open Ltd publishes under the
same licence. [NOTICE](NOTICE) has the details. plingdraw is not made, endorsed or supported by RISC OS Open Ltd.
