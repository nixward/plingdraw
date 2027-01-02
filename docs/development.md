# How `plingdraw` was developed

This document describes how the app was built, how it differs from RISC OS `!Draw`, and what was fixed and improved on
the way. The timeline covers the 127 commits from 31 December 2026 to 1 January 2027, up to `0c4a446`. Later
changes are in [CHANGELOG.md](../CHANGELOG.md).

It is a summary. The details are kept in:

- [fixes.md](fixes.md): every deliberate difference from `!Draw`, with its cause, evidence and test.
- [quirks.md](quirks.md): odd behaviour of `!Draw` that is copied on purpose, or was changed, and why.
- [re-draw-binary.md](re-draw-binary.md): how `!Draw` works, from its code and from running it.
- [re-resources-and-formats.md](re-resources-and-formats.md): its files, menus, window templates and the DrawFile format.

## Summary

`plingdraw` is a port to Rust and Linux of `!Draw` 1.47, the vector drawing program of RISC OS. It opens, edits and
saves the same DrawFiles.

- **Compatibility:** files saved by `!Draw` are saved again byte for byte, apart from the tool that was in use, which
  the test does not compare. A drawing with every type of object, saved by the port, loads in the real `!Draw` without errors.
- **Differences:** 16 mistakes in `!Draw` are fixed, and 39 of its quirks were changed to help users. 40 other quirks
  are still copied. The keys and menus follow current Linux programs.
- **Tests:** 429 pass. One more is ignored because it only writes the file for the check in `!Draw`.
- **Not confirmed:** some behaviour was only read from the code of `!Draw`, and much of the app has only been tested
  without a window. See [What has been checked](#what-has-been-checked).

## Process

### Who did what

Nick Ward directed the work and made the decisions. AI coding agents did the reverse engineering and wrote the code,
tests and documents. Gemini Carbon made the first four commits, and Claude made the other 125.

### Method

The program was built by *reverse engineering*: working out what `!Draw` does from the compiled program. Each feature
went through the same steps:

1. **Read the code.** `!Draw` is compressed on disc, so it was copied from the memory of the RPCEmu emulator while it
   was running. [annotate.py](../tools/re/annotate.py) disassembles that copy, including the old ARM floating-point
   instructions that `objdump` does not decode and that all the geometry uses.
2. **Try the real program.** Where possible, the same feature was used in `!Draw` in the emulator, and the drawing was
   saved. There are 59 of these reference files in [tests/data](../tests/data), with names that start with `draw147_`.
3. **Port the logic,** without any user interface.
4. **Replay the session in a test,** and compare the result with the reference file.
5. **Write down the findings,** saying whether each was seen in the live program or only read from the code.
6. **Connect it to the app** later, with tests that send key presses and clicks to the app without opening a window.

### Running the tests

`cargo test` runs them all. Those that compare with files from RISC OS, which are not in the repository, are shown as ignored
where the files are missing. They are looked for in `~/RPCEmu/machines/New Machine/hostfs`, or in `PLINGDRAW_HOSTFS`. See
[build.rs](../build.rs). Some exported files are also drawn by Ghostscript and `pdftoppm`, if they are installed.

GitHub runs the tests for each change to `main` and each pull request, without the files from RISC OS: see
[ci.yml](../.github/workflows/ci.yml).

### Rules

- **Stages with tests.** Each part has automated tests before the next one builds on it.
- **Use libraries for the basics.** `egui` for the interface, `kurbo` for curves, `tiny-skia` for drawing,
  `cosmic-text` for text and `undo` for history. Only what is specific to `!Draw` was written from scratch.
- **Copy `!Draw` unless there is a reason not to.** At first the rule was to fix only mistakes that damage a drawing or
  act on the wrong thing. Later, every quirk was reviewed, and those that got in the way of users were changed too.
- **Use ordinary fonts.** The app uses fonts that are commonly installed on Linux, and adds none for drawings.

The stages were not done strictly in order. Most of the drawing of text and sprites (stage 2) was left until the tools
(stage 3) had been ported.

## Timeline

Times are local (UTC+11).

| When | What was done | Commits | Tests at the end |
|---|---|---|---:|
| 31 Dec, 12:18–13:05 | Set up the tools. Read, write and show DrawFiles. Copy `!Draw` from memory | `a501070`–`bc73f86` | 7 |
| 31 Dec, 13:07–14:28 | Disassembler, grid, sprites, line and curve tools, selection, move, rotate, stretch, path editing | `df1dd51`–`f2870a1` | 84 |
| 1 Jan, 09:03–10:45 | Rectangle, ellipse and text tools, messages, templates, and the Select, Style and Transform menus. `fixes.md` and `quirks.md` started | `6041a79`–`f66b95e` | |
| 1 Jan, 10:45–12:20 | Zoom, paper, grid, Select tool, undo, scrolling and text connected to the app | `b6a3ab4`–`2525eaa` | |
| 1 Jan, 12:27–13:39 | Style menu, pictures, saving, opening, inserting, and the first Debian package | `cdfa984`–`463dac9` | 287 |
| 1 Jan, 13:55–14:31 | Object commands, modern keys, line caps, PNG and SVG export, and the check in the live `!Draw` | `b80079f`–`4cf75e0` | 331 |
| 1 Jan, 14:54–15:24 | Changes from a review of the interface, screen scaling, and editing points in the app | `310e9a9`–`3e43c75` | |
| 1 Jan, 15:26–15:41 | Review of every quirk, with 22 changed in a commit each | `2ab9c42`–`080c3ac` | 382 |
| 1 Jan, 17:39 | Licences of the crates and fonts in the package | `e151f03` | 382 |
| 1 Jan, 17:43–18:22 | Known gaps: desktop scaling, editing text in a window, tagged objects, text columns, saving parts of a drawing, clipboard, windows, printing | `5153c1a`–`8a5a03e` | 404 |
| 1 Jan, to 18:38 | Known gaps: typed amounts for rotating and scaling, several views of a drawing | `65b3dde`–`0c4a446` | 416 |

### Decisions that shaped the app

| Decision | Reason |
|---|---|
| Separate lists of fixes and quirks | So that nobody "fixes" something that is copied on purpose, or copies a mistake that was fixed |
| Modern keys by default, with no setting for the old ones | New users should not have to relearn them. All the function keys of `!Draw` still work |
| KDE's guidelines as the model for the interface | They suit a dense desktop editor, and were already the closest match |
| Mouse buttons as in KDE programs, and not Select, Menu and Adjust | The user first kept those of RISC OS, but found pressing the wheel for the menu awkward, as it scrolls so easily. Dragging points and adding to the selection also work on a touchpad now |
| Apache-2.0 only, instead of a choice with MIT | Much of the program is a port of `!Draw`, which is published under Apache-2.0 |

## Compatibility with `!Draw`

### Files

- **DrawFiles:** all the types of object that the app does not understand, or cannot decode, are kept when a drawing is saved.
- **Saved by the port:** `!Draw` loaded the test drawing and saved it again with the same contents. Only the number of the
  font and the boxes were different, and `!Draw` always works those out again.
- **Other files:** sprites, JPEGs and text files can be opened or inserted. The results match files saved by `!Draw`,
  apart from the box of text in an inserted DrawFile and unused bytes after a JPEG.
- **Damaged files:** the app refuses some files that it could not handle safely: paths that do not start with a move, as in
  `!Draw`, and objects nested more than 100 deep.

### Small differences in numbers

A Draw unit is 1/46080 of an inch, so none of these can be seen at normal sizes.

- **Coordinates** can differ by one unit, because the emulator rounds differently or because `kurbo` does.
- **Boxes of paths** can differ by a few dozen units, because `!Draw` measures curves after dividing them into lines.
- **Boxes of text** differ more, by up to 256 units (0.4 point) in the test drawing, because the fonts are not the same.

### Fonts

RISC OS fonts are replaced by similar ones on Linux, such as Nimbus Roman for Trinity and Nimbus Sans for Homerton. They
were chosen by comparing their sizes with boxes in files from `!Draw`. The drawing still names its own font. The system
font is a stretched DejaVu Sans Mono, which takes the same space but does not look the same.

### Quirks that are copied

40 quirks are still copied, for one of three reasons: changing them would make drawings look or measure differently in
`!Draw`, they need something that a DrawFile cannot hold, or a change would hardly help anyone. For example:

- Rotating a path also moves it one unit down and left each time.
- Return starts a new line of text, although the help in `!Draw` says that it finishes.
- Changing the style of selected objects also changes the style of objects drawn later.
- Only the first sprite in a file is loaded.

## Behaviour changed on purpose

### Mistakes in `!Draw` that are fixed

These damage a drawing, act on the wrong thing, or need a damaged file. "Live" means that the mistake was seen in the real
program, and "code" that it was only read from its code.

| In `!Draw` | In `plingdraw` | Known from |
|---|---|---|
| Change to move on a curve in an open path changes the shape of the next segment | The segments stay as they were | Live |
| After most changes in the path edit menu, the next one can act on an out-of-date point | The point stays picked, or the end of its segment is | Code |
| Grade can save wrong sizes for paths with different dashes | Sizes match the contents | Code |
| Convert to path deletes text in a missing font | The text is left as it is | Live |
| A message can be found with a name that is too short | The whole name has to match | Code |
| An empty scale box flattens the selection | It does nothing. Typing 0 still flattens | Live for X scale |
| A damaged file can have a zoom that divides by zero | The zoom is brought into range | Code |
| A damaged file can have a grid that divides by zero or takes very long to draw | The grid is brought into range | Code |
| Undoing a rotation puts most shapes in the wrong place | Undo and redo are exact | Live for undo |
| Undo has 8 KB by default, and one large change loses all of it | There is no limit | Code |
| The underline of large transformed text goes through the letters | It stays below the text | Live |
| Fonts used only in tagged objects are not saved | They are saved | Code |
| Undoing a dropped file does not bring back the objects it replaced | Dropped files do not replace anything | Live |
| Dropping a file that cannot be loaded deletes the selection | Nothing changes | Code |
| Undoing a change of tool after path editing takes the path out of the drawing | The edit and the change of tool are separate steps | Code |
| Looking at the points of a path recalculates its box | The box stays the same if the path does | Code |

### Quirks changed for users

**Work that could be lost**

- Inserting a file or pasting objects completes the text, path or shape being entered, instead of abandoning it.
- Files dropped on the window go to the pointer, instead of replacing the selected objects.
- A text file replaces the text of a text area only if it is dropped on one that is on top.
- A drawing does not take the name of a file inserted into it, so saving does not replace that file.
- Clicking on nothing, or looking at the points of a path, is no longer an undo step that stops redo.
- Tagged objects move, rotate, stretch and change style with the selection, and text in them keeps its font when it is pasted or inserted.
- Shift-dragging the first control point of an open path does not change its far end.

**Editing paths and shapes**

- Escape puts a dragged point back.
- The nearest point is picked, not the last one in the path.
- Double-clicking reaches every path in a stack, not only the top two.
- Entries in the path edit menu that would do nothing are greyed out.
- Double-clicking with the rectangle or ellipse tool does not leave an invisible shape.

**What is shown**

- Turned text in a missing font is drawn in the system font, not as a grey box with an error.
- The isometric grid is drawn where points snap to, and a dense grid does not hide the drawing.
- Paper limits follow the chosen paper size, all four lines can be seen, and Reset always resets them.
- Zooming to a box with Zoom lock shows the whole box, and zooming in or out after that goes to the next of the usual steps.
- Drawings open at the top of the sheet, and files are inserted where they can be seen.
- A new view starts as a copy of its window, and the zoom and grid that are saved are those of the window used to save.
- Moving objects scrolls the window at its edges. A drag that starts near an edge does not scroll at once.

### Keys

| Key | In `!Draw` | In `plingdraw` | Still does what `!Draw` did |
|---|---|---|---|
| `Ctrl+Z` | Clear the selection | Undo | `Shift+F6` |
| `Ctrl+S` | Snap to grid | Save | `Shift+F5` |
| `Ctrl+Q` | Zoom out | Quit | `Ctrl+-` |
| `Ctrl+W` | Zoom in | Close this view, or quit if it is the only one | `Ctrl++` |

- **New keys:** `Ctrl+P`, `Ctrl+N`, `Ctrl+Shift+N` for a new window, `Ctrl+O`, `Ctrl+Shift+S`, `Ctrl+Y`, `Ctrl+Shift+Z`, and `Ctrl` with `+`, `-` or `0`.
- **Undo while working:** `Ctrl+Z` and `F8` also remove typed letters and the last point of a path, and reverse single changes while
  points are edited. In `!Draw`, undo does nothing then.
- **Paste:** the copy goes beside the selection. In `!Draw` it replaces the selection, so pasting straight after copying
  seems to do nothing.

### Interface

- The single menu of `!Draw` is now a menu bar with File, Edit, View, Tools, Object and Style.
- The toolbox uses the original pictures, drawn again to be sharp on screens with a high resolution, and shows which tool
  is in use.
- A panel shows the style of the selection and changes it.
- The pointer changes with the tool, and the status bar says what to do next.
- The handle for rotating is a circle, so that it differs from the one for stretching.
- Outlines that follow the pointer are dark grey with a white edge. Those of `!Draw` were hard to see on white.
- Colour swatches are 24 points square, with a clear tick on the one in use.
- The title shows the name of the drawing, with a star if there are changes that are not saved.
- There is a prompt before changes are lost, and Return chooses Save.

### Features that `!Draw` does not have

- Export to PNG, at 300 dots per inch on a transparent background, and to SVG and PDF. PostScript is not new, but it does not need
  a printer driver.
- JPEGs that are turned or mirrored are drawn. `!Draw` shows an error on RISC OS 5.30, which can only scale them.
- Text from other programs can be pasted into the line being typed.
- Copied objects can be pasted in other programs as an SVG or a PNG.
- Changes that are not saved are copied to `~/.local/state/plingdraw/recovery` within 30 seconds. If the program stops, the next one to
  start offers to recover them.

## Bugs fixed in the port

These were mistakes in `plingdraw` or its notes, not in `!Draw`.

| Problem | Fix | Commit |
|---|---|---|
| The bounds of every drawing were stretched to the origin by the empty box of its options | The options are left out | `dd123ad` |
| Letters such as é and © were damaged by saving | Text is read and written as Latin-1 | `dd123ad` |
| Snapping a path that is opened moved its end up | It moves down, as seen in `!Draw` | `0fa4ce4` |
| Quadratic curves bulged too far when saved | They are converted to cubic ones of the same shape | `c5799f2` |
| The Y grid and its colour in a file were ignored | They are read and saved | `2c66279` |
| Some damaged files crashed the app | They are refused or handled. About 3,900 damaged files were then opened without a crash | `b503002` |
| Triangle caps, and dashes and caps in boxes, were missing or wrong | They are drawn and measured as in `!Draw` | `128996b` |
| Thin lines could hardly be seen in exported PNGs | They are as wide as a pixel at 1:1 | `b763e60` |
| Escape did not close the menus of the menu bar | It does | `44d8d3c` |
| Everything was half the right size on Xfce with 2× window scaling | The scale is read from the settings of the desktop | `55c6a0d` |

The first notes also had mistakes that were found by comparing them with the program or its files: the size of a
centimetre (18144 units, not 18141.7), the number of tagged objects (7, not 9), the default 256 colours, the shape of
pixels in some screen modes, and whether rotating by hand follows a locked grid (it does not).

## Packaging and licence

- [build-deb.sh](../packaging/build-deb.sh) builds a package for 64-bit Intel and AMD computers with Ubuntu 22.04 or later.
  It builds in an older Debian container, because a program built on a newer system does not run on older ones.
- The package was installed over an older build, started and removed in clean containers with
  Ubuntu 22.04, 24.04, 24.10 and 26.04.
- The licence is Apache-2.0. [NOTICE](../NOTICE) says where the program comes from and which files are from RISC OS.
- No version has been released yet.
- Software centres get [screenshot.png](screenshot.png) from the main branch on GitHub.

### Making a release

1. In `CHANGELOG.md`, rename "Unreleased" to the version and the date, such as `## 0.1.0 - 2027-01-31`.
2. Set the same version in `Cargo.toml`, and run `cargo check` so that `Cargo.lock` has it too.
3. For the first release, replace "There is no download yet" in the README, and "No version has been released yet" above.
4. Commit, and push `main`. When CI has passed, push a tag: `git tag -a v0.1.0 -m "plingdraw 0.1.0"`, then
   `git push origin v0.1.0`.
5. [release.yml](../.github/workflows/release.yml) runs the tests again, builds the packages and makes a draft of the release
   with their checksums. It stops if the tag, `Cargo.toml` and the changelog do not agree.
6. Look at the draft on GitHub, try the files, and publish it.

To try the packages first, make a release candidate: set a version such as `0.1.0-rc.1` in `Cargo.toml`, leave the changelog
under "Unreleased", and push the tag `v0.1.0-rc.1`. The draft is then marked as a pre-release. If something is wrong, fix it
and make `rc.2`, as a tag should never be moved.

The Windows program is not signed, and the macOS application is not signed with a developer account, so both systems may warn
about them. `gh attestation verify FILE --repo nixward/plingdraw` shows that GitHub built a file from this repository.

## What has been checked

| Compared with the live `!Draw` | Only read from its code |
|---|---|
| Line, curve, rectangle, ellipse and text tools | Zoom and paper limits |
| Main actions for selecting, moving, rotating and stretching | Settings for new drawings |
| Editing points, and every entry in the path edit menu | Scrolling at the edges |
| Select menu, except Delete; Style and Transform menus; Interpolate and Grade | How the grid is drawn, and isometric snapping |
| Clipboard and Convert to path | Most of undo, except rotation, moves, changing tool and clicks with Adjust |
| Text areas, line caps and tagged objects | How sprites are drawn |
| Inserting files, and loading a file from the port | Opening files |
| | Several windows on a drawing |

Even for features in the first column, some details are only from the code.
[re-draw-binary.md](re-draw-binary.md) says which.

**Not tried by hand, as far as the records show:** the file windows of the desktop, dropping files from a file manager,
double-clicking a DrawFile, and a package on a real desktop. The tests use stand-ins for the first two. The window for
editing text and the selection of single columns have only been tested without a window.

CI builds the package, installs it on the oldest and the newest Ubuntu LTS, and opens, changes and saves a drawing there on a
virtual screen (`packaging/test-deb.sh`).

## Known gaps

- `!Draw` 1.46, in the ROM of RISC OS 5.30, is a different build from 1.47. It is not known whether it behaves differently.
  There is nothing to port until a difference is found, which needs the same sessions in both. The port follows 1.47.
- Printing was only tried by printing to a file, and not with a printer. None was set up on the computer used.
- Positions are rounded to whole Draw units, as in `!Draw`. [proposal-f64.md](proposal-f64.md) weighs up a change to `f64` and
  a new file format.
- It was not tried on a Wayland desktop, where it needs XWayland. [proposal-wayland.md](proposal-wayland.md) weighs up native
  support.

## Sources

This document was written from the Git history, the other documents in this folder and the saved logs of the sessions with
the AI agents. The logs are not in the repository. What they say about checks by hand may be incomplete, and the test count is
from 1 January 2027.
