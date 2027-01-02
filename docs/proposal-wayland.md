# Proposal: native Wayland support

**Status:** an idea for later. Nothing here has been decided or started. Written on 1 January 2027.

**Recommendation:** keep X11 as the default, and add Wayland as something users can turn on. Make it the default only when
dropping files and copying drawings both work there. First find out whether there is a visible problem now: see
[What to check first](#what-to-check-first).

This comes from reading the code of the app and its libraries. Nothing was tried in a Wayland session. What still has to be
confirmed is marked *to check*.

## Where it is now

X11 and Wayland are two ways for a program to talk to the desktop. XWayland is an X server that runs inside a Wayland desktop,
so that programs for X11 still work.

- The app always uses X11, because `Cargo.toml` only turns on the `x11` feature of `eframe`. On a Wayland desktop it needs
  XWayland, and without it the app does not start.
- The Wayland crates in `Cargo.lock` come from the clipboard support of `egui-winit`. They do not make the window native.
- Xubuntu normally uses X11, so nothing changes there. Ubuntu's GNOME desktop has had no X11 session since 25.10, but still
  includes XWayland.

## For and against

### For

- **Sharper on scaled screens.** At scales such as 125% or 150%, a desktop may stretch the windows of XWayland, which blurs
  thin lines and text. This depends on the desktop and its settings (*to check*).
- **Screens with different scales.** X11 has no proper scale for each screen, so a laptop and an external screen may not both
  look right.
- **No need for XWayland,** if a desktop stops including it.

### Against

- **Dropping files on the window would stop working,** with the present version of `winit`.
- **Two ways to run** must be tested for each release, on more than one desktop.
- **Xubuntu gains nothing** while it uses X11.

## What would have to change

Adding `wayland` to the features of `eframe` is the easy part. `winit` then uses Wayland whenever `WAYLAND_DISPLAY` is set,
even if there is also an X server, so that alone would change the default.

| Area | Now | On Wayland |
|---|---|---|
| Dropping files (`src/app/files.rs`) | `winit` reports them | `winit` 0.30.13 only does this on X11. It needs a later version, or code of our own |
| Copying drawings (`src/desktop_clipboard.rs`) | `SystemClipboard`, with `clipboard-rs` | It would still go through XWayland, which may not be reliable from a native window (*to check*). `clipboard-rs` has a `wayland` feature, but that needs a protocol which GNOME may not offer (*to check*) |
| Scale (`src/desktop_scale.rs`) | Corrects the scale that `winit` finds under Xfce | Should be skipped, both at the start and when settings change. Wayland tells `winit` the scale |
| Title bar | Drawn by the desktop | GNOME expects programs to draw their own. `winit` has a plain one, and a better one with its `wayland-csd-adwaita` feature (*to check*) |
| Windows for files and printing | Desktop portals | Should work, but may not stay in front of the main window (*to check*) |
| Package (`packaging/build-deb.sh`) | Depends on the X11 libraries | Also needs those for Wayland |

## Options

| Option | Work | Main problem |
|---|---|---|
| A. Leave it as it is | None | May be blurred on scaled screens, and needs XWayland |
| B. Build in both, with X11 unless the user asks for Wayland | Small to start | Few people will find it |
| C. Build in both, with Wayland where there is one | Medium | Files cannot be dropped until that is solved |
| D. Only Wayland | Medium | Does not run on Xubuntu's X11 session, so this is ruled out |

B leads to C, and can be stopped at any point.

## Stages

X11 must work exactly as before at every stage.

1. Build in both. Choose X11 through `event_loop_builder` in `NativeOptions`, unless a variable such as
   `PLINGDRAW_WAYLAND=1` is set. Put the choice in a function of its own, with tests.
2. Skip `desktop_scale` on Wayland, and sort out the title bar.
3. Add a clipboard for Wayland that implements `DesktopClipboard`. It must offer a DrawFile, SVG and PNG, as now.
4. Make dropping files work.
5. Use Wayland by default where there is one, and keep a way to choose X11. Update the README and the package.

The automated tests run without a window, so they cannot cover most of this. Each stage needs to be tried by hand on GNOME, and
preferably on KDE too:

- Scales of 100%, 125%, 150% and 200%, and moving the window between screens with different scales.
- Copying and pasting between two windows of the app, and with a program such as Inkscape, in both directions.
- Dropping a DrawFile, a sprite file and a JPEG, and where they land.
- The title bar, resizing, and the icon in the dock.
- The right button for the menu, Ctrl with the wheel, and scrolling and pinching with a touchpad.
- Opening, saving and printing.

## What to check first

- Run the present version on Ubuntu's GNOME desktop at 125% and 150%. **If it looks sharp, this can wait.**
- Does GNOME offer the clipboard protocol that `clipboard-rs` needs?
- Does a later version of `winit` report dropped files on Wayland, and does `eframe` use it yet?

## When to reconsider

- Someone reports blurred drawings or the wrong size on a Wayland desktop.
- Xubuntu changes to Wayland by default, or Ubuntu stops including XWayland.
- A version of `eframe` comes out in which files can be dropped on Wayland.
