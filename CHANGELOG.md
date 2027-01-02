# Changelog

## Unreleased

### Added

- It runs on Windows and macOS, where Print opens the page in another program.
- The options `--help` and `--version`.
- Saving asks first if another program has changed the file.
- A drag with the middle button moves the view. The wheel does nothing while it is pressed.
- Ctrl and the wheel, or a pinch on a touchpad, zoom around the pointer.
- Changes that are not saved are copied within 30 seconds. If the program stops, the next one to start offers to recover
  them.
- A manual page, and a description for software centres.
- Several views of a drawing, and new windows.
- Printing, and exporting PDF and PostScript.
- Objects can be copied to other programs, and between windows.
- The selection, and sprites, text areas and JPEGs in it, can be saved as files.
- Rotating and scaling by typed amounts.
- A window for editing text, and single columns of text areas can be selected.
- The drawing tools, styles, editing paths, undo, and opening, saving and exporting drawings.

### Changed

- Large drawings, and those with much text or many pictures, are drawn faster. Undo no longer keeps more copies of
  pictures that did not change.
- Drawings are drawn by several threads at once, and the app can be used while it exports a picture.
- Save, in the question before a drawing is closed, only asks for a name if the drawing has none.
- The right button opens the menu at the pointer, about the object there, and finishes what is being drawn. It was the middle
  button, where the wheel scrolled the drawing by accident.
- Shift with a click adds an object to the selection or removes it, and Shift with a drag adds those inside a box. The
  right button did this before.
- Points of a path are dragged with the left button, not the right one. A click outside the path finishes editing.
- Zooming to a box and setting the limits of the paper are in the View menu. They were drags with Shift or Ctrl, which
  were hard to find and easy to do by accident.
- The menus and panels use a newer version of `egui`. A tool that cannot be used is dimmer in the toolbox.
- The program is a fifth smaller than it would be otherwise, but takes a few minutes to compile for release.
- The pictures in the toolbox are sharp on screens with a high resolution.
- Files dropped on the window go to the pointer, and do not replace the selected objects.
- `F8` undoes the same as `Ctrl+Z`.
- Typed numbers that are out of range are brought into range.
- The size of everything follows the scale of the desktop without a restart.

### Fixed

- Nothing happened after choosing Open, Insert or Save as on a desktop without a window for choosing files. Now there is an
  error. The package also installs `libdbus-1-3`, which those windows need.
- The windows for choosing files and printing could open behind the app. They stay in front of its first window.
- A file that could not be saved or exported was only mentioned in the status bar. Now there is a window.
- While a private file was being saved, other users could read the new one for a moment.
- Saving to a link to a file that is not there replaced the link. Saving failed if the name was very long, or if the file
  could be changed but not its directory.
- The README said that a double-click edits the points of a path. It selects what is below.
- A very quick click, such as a tap on a touchpad, could do nothing on the drawing.
- Saving over a read-only file replaced it. Now it is an error.
- Curves with dashes of 0, which are dots, froze the program and used up the memory.
- So did objects in damaged files with very large coordinates, and selecting one with a very large box.
- While a point was dragged, the segments beside it were also shown where they had been. As in `!Draw`, a path is now only
  an outline while its points are edited.
- The points already placed had no boxes while a line or curve was being drawn.
