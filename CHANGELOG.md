# Changelog

## 1.0.36 - 2026-12-27

Found by driving the real window instead of reading the code - the first of these explains
most of the 1.0.35 report.

### Fixed
- **Every click threw the selection away.** A mouse release that did not land on a thumbnail
  cleared the selection - and it did not matter where the release happened: a toolbar button,
  a dialog button, the scroll bar. That is why Contact Sheet, HTML Gallery, Lightbox and
  Transform "dropped the selection and used the whole folder". The clearing now happens only
  for a click inside the picture pane that hits nothing, which is what the Options setting
  says. Verified in the running window: one image selected, Contact sheet reads
  "1 selected images."; a selection box over four images reads "4 selected images.".
- **Select all files really selects.** It only wrote "N items in folder" into the status bar;
  it now selects the folder and says how many.
- **The tool scope follows the captured selection.** Contact sheet, HTML gallery, lightbox,
  transform and conversion take the files they were opened for, so nothing that happens while
  the dialog is open can change which images they work on.
- **Selection boxes and row keys were re-checked in the running window**: a band drag selects
  what it covers, UP/DOWN move by a whole row and keep the column, and going up a folder keeps
  the folder you came from highlighted.

### Debug support (no effect on normal use)
- `DET_VIEW_GEO=1` makes the window write the rectangle of every named control to
  `%TEMP%\det_view_geo.txt`, so a test can click "contact sheet" instead of guessing pixels.
  `--verbose` additionally logs drag starts and tool scopes.

## 1.0.35 - 2026-12-27

### Fixed
- **Dragging pictures out of the window.** A drag that starts on a thumbnail is now a real
  shell drag (an OLE drag source built from the files), so it can be dropped on Explorer, the
  desktop or Photoshop. The rubber band starts on empty space only - that was the whole
  problem: every drag began a selection box, so nothing could ever leave the window.
- **The selection box no longer moves the view.** egui scrolls a scroll area while it is
  dragged, which moved the whole grid during a band drag; the view now only follows the
  pointer when it reaches the top or bottom edge of the pane.
- **UP and DOWN move by a whole row** in the thumbnail grid instead of moving the selection
  sideways.
- **Going up a folder keeps the folder you came from highlighted** in the pane, and scrolls it
  into view - the behaviour Windows' own tree has.
- **The empty-space context menu works.** Its actions were collected into a variable that had
  already been applied, so New Folder / Select all / Refresh did nothing. Paste joined them.
- **Folder captions are no longer clipped** where a g, j or p hangs below the baseline.
- **The tool buttons keep the selection.** Contact sheet, HTML gallery, lightbox, transform and
  conversion now capture the selection when they are pressed and only fall back to the whole
  folder when nothing is selected.
- **The slide show starts.** The button only set the full-screen flag, and the click that
  started the show was read as "stop the show" on its first frame.
- **The slide show stops after the last image** instead of starting over.
- **Image properties opens for RAW files and stays open.** The dialog followed the live
  selection, so any click that cleared it closed the dialog, and its buttons only worked after
  another action had run.
- **Lightbox is in the right-click menu**, under Transform.
- **Rename series accepts any start number.** It was forced to the first free number, so a
  folder of 1230 images could not start below 10000. Target names that already exist are red.
- **Cancel works on a contact sheet of hundreds of images**: the flag was only checked between
  sheets, and a sheet was every image.
- **The toolbar and About agree on the file count** - one of them counted cache hits.
- **Dates read 08.09.2023 18:08**, as in ACDSee and Explorer.

### Added
- **Status bar** under the grid: total files and size, the selection, and for one image its
  size, date, name, pixels and format. Transient messages moved to the end of it.
- **Full screen status bar** on B, remembered between runs.
- **Full screen right-click menu**: delete to the Recycle Bin, delete permanently, the status
  bar switch and exit full screen.
- **Random slide show** in both context menus.
- **Browse...** in the conversion dialog, using the shell's own folder picker.
- **External editor.** EDIT... sends the selected files to the program chosen in the new
  Options - Editor tab.
- **Options - Display** has a real switch for keeping the thumbnail cache on disk.

## 1.0.34 - 2026-12-21

### Fixed
- **No console window behind the viewer.** The window was built as a console program, so
  Windows opened a black console window together with it and kept that window alive for as long
  as the viewer ran. It is a real GUI program now: started from Explorer, from the shortcut or
  from a file association, there is only the viewer window. A terminal that started it still
  receives the diagnostics, `--verbose` included, because the app borrows its parent console
  when there is one and stays silent when there is not.
- **Helper programs no longer flash a console of their own.** A console program started from a
  GUI process is given a fresh console window unless it is told otherwise, so registering file
  associations, unpacking an update and running `dcraw.exe` now all ask for CREATE_NO_WINDOW.

## 1.0.33 - 2026-12-10

### Fixed
- **Arrow-key navigation, at last.** `step()` had a branch that cycled inside the current
  selection, guarded by a flag that was initialised true and never changed. After clicking an
  image, "next" moved to the same image forever - which is why the keys appeared dead. The branch
  now applies only in full screen with a real multi-selection. Verified by clicking a thumbnail,
  posting three RIGHT presses and capturing the window before and after.
- **Every dialog is modal**, including About, Options and Cache, and clicking behind one no longer
  reaches the images.
- **Toolbar buttons no longer clear the selection**: the empty-space deselector only fires inside
  the picture pane (it was firing on toolbar and scrollbar clicks).
- **The scrollbar no longer draws a selection box**: a press in the last 18 px starts no marquee.
- **Renames made in Explorer refresh the view.** The folder fingerprint was entry count plus
  newest mtime, and a rename changes neither; it now hashes the names.
- **Delete wording**: DEL asks about the Recycle Bin instead of saying "permanently".
- **Purge cache on exit is remembered.**
- **Slideshow actually enters full screen**; the toolbar button only flipped a flag.
- **Lightbox "next free"** counts only the names its own template produces, so `AAA###` starts at
  001 even when unrelated `800_7995.NEF` files exist.
- **Deleting in full screen** stays there on the next image, and leaves when the folder is empty.

### Added
- **Print Screen support** in the clipboard watch: the Print key leaves `CF_BITMAP`, not a DIB,
  so that path is decoded through `GetDIBits` (verified: 240x160 -> PNG).
- **Panning when zoomed**: drag with the left button, or use the cursor keys; arrows step images
  only when the picture is not zoomed in.
- **Photoshop's zoom chords**: CTRL+Numpad0 fits, CTRL+ALT+Numpad0 is 1:1.
- **Viewport-first thumbnail decoding**: jobs are ordered by whether they are on screen, then
  outwards, instead of by distance from the selected image.
- **About**: "Install me" when running portable, and "Clear cache".

## 1.0.32 - 2026-12-07

### Added
- **Screenshots from the clipboard.** When the clipboard gains an image - Win+Shift+S, the Print
  key, or any program that publishes a DIB - DET_VIEW offers to save it as a PNG in the current
  folder, with an editable name (`clipboard-YYYYMMDD-HHMMSS.png`) and the new file selected.
  Files on the clipboard are never mistaken for an image. Verified against a real `CF_DIB`; there
  is also `det_view.exe clipboard-save <file>` for scripting.
- **BACKSPACE goes one folder up**, and at a drive root it lists all drives ("This PC").
- **HOME / END** jump to the first and last image.

### Fixed
- **Contact sheet rebuilt.** 320 px cells by default, captions scaled to the cell and clipped to
  it (the old scale/truncation arithmetic produced either 8 px text or `5050-01-12..`), a small
  margin, and centred pictures. Numbers continue the series instead of overwriting.
- **Conversion shows a percentage** with a count, counting skips and failures too, and Cancel
  stops after the current image.
- **The progress dialog's dim layer sat on top of its own buttons**, which is why clicking
  anywhere seemed to disable the dialog. It is now underneath.
- **A modal dialog no longer lets a drag behind it change the selection** (the marquee is driven
  from the pointer and ignored the layer).
- **Details view**: clicking empty space clears the selection, and right-clicking it opens the
  folder menu.

### Changed
- Version in the title bar; DEL goes to the Recycle Bin after asking, SHIFT+DEL deletes for good
  after asking.

## 1.0.31 - 2026-12-07

### Changed
- **Tools offers only what applies**: "Install on this PC" while running portable, "Uninstall" once
  installed, instead of both at all times.
- **About says where this copy runs from** - the install folder, or that it is portable and how to
  change that.

### Note
- Published as the target for 1.0.30's new startup check: start 1.0.30 and the offer should appear
  on its own, without forcing the check.

## 1.0.30 - 2026-12-07

### Fixed
- **The update check only ran once every 24 hours**, so a release published after the last check
  was not mentioned until the next day - which is what happened when 1.0.29 came out an hour
  after 1.0.28 was installed. DET_VIEW now asks on every start; a popup for the same version is
  still shown at most once a day, and never while a dialog or the rename box is in use (it waits
  until you are free).
- **The version is in the title bar**, directly after the name: "DET_VIEW 1.0.30 - <folder>". A
  separate line was overwriting the title every frame, so the earlier change never showed.
- The update dialog no longer carries a redundant OK/Cancel row under its own buttons, and RETURN
  now means "Update now".

## 1.0.29 - 2026-12-07

### Fixed
- **Skipping a version silenced it even when asked for.** "Don't ask again" now applies to the
  automatic daily offer only; Tools > Check for updates still reports it, marked as previously
  skipped, so a version you changed your mind about is not unreachable.

## 1.0.28 - 2026-12-07

### Fixed
- **Uninstall left the shortcuts behind and a console window appeared.** The shortcuts are now
  removed by the program itself from every place one can land (Desktop, a OneDrive-redirected
  Desktop, the public Desktop, Start Menu) instead of a PowerShell call whose failure was
  invisible. The removal no longer writes a batch file that deletes itself - that is what printed
  "The batch file cannot be found" - and it runs hidden, so no window appears.
- **The update script had the same self-deletion flaw** and now lives outside the folder it
  removes.
- **The shortcuts now use DET_VIEW's icon.** The icon was in the repository but was neither
  shipped nor referenced, so shortcuts fell back to the executable, which carries no icon
  resource. The .ico ships in the package, the shortcut points at it, and the window uses the same
  artwork.
- **"Don't ask again for this version"** in the update dialog. The skipped version is remembered;
  a newer one is offered normally.

## 1.0.27 - 2026-12-07

### Fixed
- Every plain message dialog was titled "Lightbox", left over from when it was first needed
  there. It now says DET_VIEW, so an update offer, a rename refusal and a delete failure are not
  labelled with the wrong feature.

### Note
- This release exists so 1.0.26's updater has something to find: install 1.0.26, then use
  Tools > Check for updates to watch the download-and-swap path work end to end.

## 1.0.26 - 2026-12-07

### Added
- **Tools > Install on this PC** copies the program to
  `%LOCALAPPDATA%\Programs\DET_VIEW` and creates a Desktop and a Start Menu shortcut. Per user, so
  no administrator rights are needed, and the portable copy keeps working exactly as before.
- **Tools > Uninstall** removes the shortcuts, the registry entries and that folder. If the running
  copy *is* the installed one, the folder is removed a moment after the program exits, since
  Windows will not let a program delete itself while it runs.
- **Update check.** DET_VIEW asks GitHub once a day (background thread, nothing blocks) and shows a
  dialog when a newer release exists: **Update now**, **Download page**, or Later. Update now
  downloads the release zip, unpacks it, and swaps the files and restarts after the program exits.
  Settings, cache and images are untouched. **Tools > Check for updates** asks immediately.
- Uses the Windows HTTP stack (WinHTTP), so no TLS crate or runtime had to be added; verified
  against the live API during development.

## 1.0.25 - 2026-12-07

### Fixed
- **Copy and paste now work.** egui translates CTRL+C / CTRL+X / CTRL+V into its own
  `Event::Copy` / `Event::Cut` / `Event::Paste` and never delivers the keys, which is why
  every handler so far was looking for an event that does not exist. Paste additionally never
  fires for a clipboard holding files (egui only reports text), so CTRL+V is watched by a small
  thread and the files are pasted through the same code as drag-and-drop. Pasted files are left
  selected, as Explorer does.
- **SHIFT+DEL deletes.** On Windows egui maps SHIFT+DEL to `Event::Cut`, so no Delete key ever
  arrived. It now deletes permanently; CTRL+DEL does the same as a second binding.
- **DEL deletes the whole selection to the Recycle Bin.** It used to delete only the first
  image, permanently. SHIFT+DEL and CTRL+DEL bypass the bin.
- **Dialogs are modal**: a dim layer swallows clicks, so the window behind cannot be operated.
  RETURN presses the default button (Build / Apply / OK), ESC closes.
- **Rename (F2)**: the extension stays visible and editable, only the name is preselected, ESC
  cancels, picking another image closes the box, the hover tooltip no longer covers it, and the
  editor no longer shifts the tiles - it floats above the grid instead of growing the cell.
- **Rename in the details view** works (via the rename dialog).
- **Rename series and the lightbox continue from the next free number** instead of colliding.
- **The folder pane no longer keeps the previous folder's list.** An empty folder was treated
  as a failed read, so entering a folder with no subfolders left the old list - including the
  folder just entered - in the pane.
- **Selection box in the details view**, driven from the pointer like the thumbnail grid.
- **Shift + arrow keys extend the selection** from the last click (the anchor was never set).
- **Transform keeps the selection** after applying.
- **No selection means the whole folder** for rename (F2 opens Rename series for all images);
  contact sheet and HTML gallery already behaved this way. DEL and Transform deliberately do
  not: a stray keypress must not destroy a folder.

### Added
- The window title carries the version, so it is obvious which build is running.
- `DET_VIEW_INPUT_LOG=1` writes every event and clipboard result to
  `%APPDATA%\det_view\input.log`.

## 1.0.24 - 2026-12-06

### Fixed
- **DEL and CTRL+C/V are read from the frame's raw input events.** Widgets such as a text
  field call `consume_key()`, which removes the event from the list `key_pressed()` reads -
  so the shortcut never fired even though the key arrived. The raw list cannot be consumed.
  This applies to DEL, SHIFT+DEL, CTRL+C, CTRL+X and CTRL+V.
- **A failed clipboard write is now a dialog** ("another program is holding it"), not a line in
  the info strip, so a silent failure is impossible.

### Note
- If copying still produces nothing, the right-click **Copy** item uses the same code path and
  will show the same message: that separates "the key never arrived" from "Windows refused the
  clipboard", which are different bugs.

## 1.0.23 - 2026-12-06

### Fixed
- **SHIFT+DEL and CTRL+C/V still did nothing.** The address bar was a permanent text field,
  so it held the keyboard: egui offered DEL and CTRL+C/V to it first, and the "typing" guard
  blocked DEL outright. The address bar is now a **label that becomes a field only when you
  click it**, so while browsing nothing owns the keyboard. That was the last consumer of those
  keystrokes - F2 worked precisely because text editing does not use it.
- Clipboard write failures and delete failures are dialogs, and a failed delete names the file
  and the Windows error instead of staying silent.

### Added
- `DET_VIEW_INPUT_LOG=1` shows an overlay with the focused widget and the key events the app
  actually receives, so a remaining keyboard problem can be measured instead of guessed at.

### Note
- The clipboard round-trip test added in 1.0.22 uses the real clipboard and will replace its
  contents while the test suite runs. Sorry to anyone who pasted a stray "det_view clipboard
  test.txt" - that was the test, not the copy feature.

## 1.0.22 - 2026-12-06

### Fixed
- **CTRL+C/V and SHIFT+DEL did nothing.** The address field kept egui's keyboard focus after
  being used, so it swallowed CTRL+C and CTRL+V as text editing and tripped the "is the user
  typing" guard for DEL. Focus is now tracked per widget, and a click in the folder view hands
  the keyboard back to the app. A round-trip test (set the clipboard, read it back) proves the
  CF_HDROP block itself is valid on this machine.
- **SHIFT+DEL works from the delete dialog too**, and a file that cannot be removed now says
  which one and why instead of silently doing nothing.
- **Clipboard write failures are a dialog**, not a line in the info strip, and the clipboard
  open is retried ten times because other programs hold it briefly.

## 1.0.21 - 2026-12-06

### Fixed
- **Transform still crashed on Apply** - I had fixed the folder reload but left one inline
  release of the preview texture, which the right-hand pane had already painted that frame.
  Nothing that frees a texture runs during a frame any more; the reload clears them at the
  start of the next one.
- **RETURN in the rename field opened full screen** instead of committing: the shortcut guard
  did not know about the inline editor.
- **DEL, SHIFT+DEL, CTRL+C/V and PAGE keys were dead after clicking anything.** A second,
  older "is the user typing" check was still in use for those handlers, and it treated any
  focused widget as a text field. There is now one guard for the whole frame.
- **Selection box never worked.** It depended on the scroll area passing clicks through to a
  background widget; it is now driven from the pointer directly, so a drag on empty space
  starts it in any direction, and a click that lands on no tile clears the selection.
- **CTRL + arrows did nothing** in the details list; they now add the row the cursor reaches.

### Changed
- Rename refusals (empty name, existing file) appear as a dialog instead of a line in the info
  strip, and error messages in that strip are now red and bold.

## 1.0.20 - 2026-12-05

### Added
- **Rename happens in place.** F2 (or the right-click menu) turns the name under the thumbnail
  into an editable field with the name preselected and the extension left alone. RETURN
  renames, ESC cancels, an existing name is refused rather than overwritten. A multi-selection
  still opens Rename series.
- **Selection box in the details view**, matching the thumbnail grid: drag on empty space,
  CTRL-drag to subtract.

### Changed
- The manual is regenerated for 1.0.20 and ships inside both packages as well as on its own.

## 1.0.19 - 2026-12-05

### Fixed
- **Details view: UP/DOWN now walk the rows as they are displayed.** Navigation used the
  internal index order, which is the file order, not the sorted order the list shows - so the
  cursor moved to a row that was somewhere else entirely. SHIFT/CTRL ranges follow the same
  visual order now.
- **Contact sheet captions no longer merge.** Each caption is clipped to its own cell (with
  ".."), and the 8-pixel bitmap font is scaled with the cell size so the text is readable
  instead of a smear.
- **A large folder fills the viewport first.** Decode jobs are ordered by distance from the
  current image instead of folder order, so scrolling into 600 raws no longer shows a screen
  of empty tiles while the far end decodes.
- **Lightbox refusals are a dialog**, not a line in the info strip: an existing name, an empty
  name or duplicates now say so in a window that cannot be missed.

## 1.0.18 - 2026-12-05

### Fixed
- **Lightbox crashed after renaming** with the same "Texture ... has been destroyed" error as
  Transform. The cause was structural: a folder reload frees every thumbnail texture, and it
  was running *after* the frame had already painted them. `scan()` now only queues the work;
  the real load happens at the start of the next frame, before anything is drawn. That covers
  Lightbox, Transform, rotate, mirror and every folder change in one place.
- **Folder rows in both panes** are left-bound now, with no border, and the whole line plus
  the icon is clickable - they were centring themselves inside a sized button.
- **Clicking empty space clears the selection** over the whole pane instead of a strip at the
  bottom, and a drag started on empty space begins the selection box.
- **DEL deletes the selection** (SHIFT+DEL deletes without asking), as in Explorer.
- **The address box behaves like Explorer's**: focusing it selects nothing but clears the
  field, so a pasted path replaces the current one without extra clicks; leaving it empty
  restores the path.

## 1.0.17 - 2026-12-05

### Fixed
- **Transform / rotate / mirror crashed the program.** Not a file problem at all: the frame
  draws the grid first and runs the dialogs afterwards, so applying a transform destroyed
  thumbnail and preview textures that the frame had *already painted*. wgpu then rejected the
  frame with "Texture ... has been destroyed". Everything that frees textures (rescan,
  cache clear, preview reset) now happens at the start of the next frame, before a single
  widget is drawn. This affected both JPEG paths and every transform, which is exactly what
  Detlef saw - the rotation was written, then the window closed.
- **The crash log was written to only one profile folder.** It now goes to both
  `%APPDATA%\det_view\crash.log` and `%LOCALAPPDATA%\det_view\crash.log`, because settings
  live in the first and the cache in the second.

### Added
- `DET_VIEW_SELFTEST_PANIC=1` writes a deliberate crash entry, so the log can be proven to
  work without waiting for a real failure.

## 1.0.16 - 2026-12-04

### Fixed
- **EXIF was read with the wrong base offset.** Tag values are relative to the TIFF header,
  which sits ~30 bytes into a JPEG but at 0 in a raw file; without the base, JPEG strings
  came back truncated ("NIKON CORPORATION" read as "RPORATION") and the rationals were lost.
  Camera, lens, ISO, aperture, shutter, focal length and date now all read from JPEGs.
- **Nikon lens names are read from the maker note** (tag 0x0084), which is where a D800
  actually records them - the standard IFDs have no lens tag at all.
- **Raw thumbnails now honour the camera rotation**, from either container (JPEG or TIFF).
- **Shortcuts were dead whenever any widget had focus** - the "is the user typing?" test was
  "something has focus", so arrows, RETURN and CTRL+C all stopped working. It now only defers
  to a dialog or the folder field.
- **The first thumbnail row was shifted a cell**: the empty-space target was allocated inside
  the grid, taking a slot in the row.
- **Clicking empty space did not clear the selection**; it now does, and offers New Folder,
  Select all and Refresh on the right button.
- **The rubber band selected nothing** - it hit-tested before the tiles existed. It is
  resolved after the tiles, works in any drag direction, and is drawn as a visible blue box.
- **Thumbnail captions straddled the tile edge**; the caption block is inside the tile now.
- **Typing in Rename/Describe reverted every keystroke** and backspace did nothing: the text
  buffer was rebuilt from the model each frame. It is a real buffer now; rename also warns
  when the target name exists, and switches to the series dialog for a multi-selection.
- **Dialogs outlived their folder** (Transform, Lightbox, Image properties) and crashed;
  any dialog now closes when the folder changes.
- **The contact sheet was close to unusable**: nearest-neighbour resampling, images pinned
  top-left, and labels drawn on top of the pictures. It now reserves a label band, centres
  with margins, and resamples with CatmullRom.
- **The HTML gallery used the same resampling** and a low JPEG quality; both raised, stale
  thumbnails are cleared on rebuild, and it warns when it will overwrite an existing page.
- **Lightbox did not refresh the grid after renaming.**
- **The quick bar carried the slide interval and mirror/flip buttons** that live elsewhere.
- Folder-pane names are left-bound; **descript.ion "Describe" is retired** as requested.

### Added
- A **crash log** at `%LOCALAPPDATA%\det_view\crash.log` (message, location, backtrace).
- Transforms run inside `catch_unwind`, so one bad file cannot take the window down.
- HTML gallery: hide the file extension in captions.

## 1.0.15 - 2026-12-04

### Fixed
- **RETURN in the folder path opened the current image** instead of navigating; no shortcut
  fires while a text field has focus, which also stops the arrow keys shuffling images
  behind the Rename and Lightbox dialogs.
- **The transform dialog crashed when the folder changed**; it now pins its file and closes.
  Turn left and turn right are mutually exclusive - the last click wins.
- **Slideshow did nothing but relabel its button**: it now goes full screen and starts on
  the selection.
- **RECOVERY and the other Windows system folders** are hidden at a drive root.
- **Copy / cut / paste** use the Windows clipboard with the whole selection, from the
  keyboard and from the right-click menu; paste never overwrites silently.
- **SHIFT + arrows** grow the selection from a fixed anchor instead of dragging two images.
- **Zooming keeps the selected image on screen**; full screen walks only the selected images.
- **Clicking empty space clears the selection** (switchable in Options), and right-clicking
  it offers New Folder, Select all and Refresh.
- **Whole rows are clickable** in the details view and the folders pane, icon included; the
  pane scroll bar only appears when it is needed.
- **A new folder starts with nothing selected.**
- **Text fields have a visible border** in the light theme.
- **Contact sheet**: label checkboxes (file name, pixels, file size), the count follows the
  selection, and the dialog closes when the folder changes.
- **Lightbox**: refuses a rename that would overwrite an existing file, and closes after a
  successful run.
- **Conversion**: quality is disabled for formats that have none, Overwrite/Skip are
  disabled when writing to another folder.
- **Image properties** is wider and resizable; EXIF dates are sanitised.
- **HTML gallery** is written as flex cards with inline CSS instead of a 2001 table, from a
  new dialog that sets the file-name caption, the image size and JPG / WebP / PNG.
- **RAW thumbnails respect the camera rotation** - they were the only place it was ignored.
- **Rename templates keep a history** of the last five, reachable from a dropdown.
- **Caching gives the open folder priority**: a folder change abandons the previous
  folder's queued work instead of competing with it.

### Added
- **Selection rectangle**: drag on empty space to select a block of images, CTRL-drag to
  remove them from the selection.
- **Hover preview in the details view**: a small thumbnail follows the cursor.

## 1.0.14 - 2026-12-03

### Fixed
- **The transform dialog crashed after applying.** "Turn left" on a large file rotated the
  full image three times, allocating three complete copies; it is a single rotation now.
- **Thumbnail captions overlapped the image at small sizes** and the last line was clipped:
  the tile now grows to hold the caption block instead of shrinking the image into it.
- **Long folder names spilled outside their tile** - the label is clipped to the tile.
- **Cursor keys could not move the current image in the thumbnail view.** Moving cleared
  nothing, so the old multi-selection kept painting itself over the new position.
- **RETURN in the folder path opened the selected image** instead of navigating.
- **Clicking a folder that no longer exists crashed** the program; a missing folder is now
  refused with a message.
- **The Properties dialog crashed when the folder changed underneath it**; it now closes.
- Full screen draws without the panel frame.

### Added
- **Transform in the quick access bar**, replacing the separate rotate 90 / mirror / flip-v
  buttons.
- **The transform preview shows the result** of the selected toggles, and the toggles look
  like buttons.
- Thumbnail cache statistics moved into Help &gt; About.

## 1.0.13 - 2026-12-03

### Fixed
- **The window lost its frame for good** once full screen had been used: the title bar, the
  minimise/maximise/close buttons and the ability to drag the window never came back,
  because the decorations were switched off and never restored.
- **Drive roots showed no subfolders in the thumbnail view** - the empty-folder branch
  returned before drawing the folder tiles, so only the details view listed them.
- **The folder pane sometimes forgot its subfolders** after a directory read failed; the
  previous list is now kept.
- **The first row shifted one column** when only the ".." tile was present.
- **Caption lines merged at larger thumbnail sizes**; line spacing now scales with the text.
- **The details view context menu** is the same as the thumbnail one.

### Added
- **Transform dialog** (right-click &gt; Transform..., or **Ctrl+J**): mini preview plus
  Turn left, 180, Turn right, Mirror H and Mirror V toggles, applied to the whole selection.
  JPEG rotations rewrite the EXIF orientation and stay lossless.
- **The folder path is editable**: type an address and press RETURN.
- **Buttons look like buttons** - every toolbar control now has a visible face.

### Changed
- Folder list sorted the way Explorer does, case-insensitively.
- Thumbnail cache statistics moved into Help &gt; About (they were debug information).

### Removed
- The ".. up" button - the path field and the ".." tile replace it.

## 1.0.12 - 2026-12-02

### Added
- **Lossy WebP.** The quality slider now applies to WebP as well as JPEG; the previous
  encoder could only write WebP losslessly, which made the slider a lie for that format.
  A 324 KB PNG converts to a 45 KB WebP at quality 90.

### Fixed
- **Pre-loading threw away its own work.** Every selection change replaced the channel the
  prefetched images were arriving on, so moving quickly through a folder discarded exactly
  the decodes that were meant to make it feel instant. A batch in flight now finishes
  before a new one is started.

### Documentation
- **Manual regenerated** for 1.0.12: full screen, the details view, the properties dialog
  with EXIF removal, conversion with quality, the cancellable progress dialog, the Tools
  cache dialog and the current keyboard shortcuts.
- **Detlef Amend is credited** in the manual and the README for beta testing and product
  direction.

## 1.0.11 - 2026-12-02

### Fixed
- **Right-click did not select the image under the cursor**, so Properties and the other
  context commands acted on the previously selected file - or on nothing. Right-click now
  selects first, in both views.
- **Context menu Open shows the image full screen** instead of in the windowed viewer.
- **Details view: multi-select works** (SHIFT extends from the anchor, CTRL toggles), the
  scroll bar sits at the pane edge, folders show the folder icon instead of `[dir]`, and
  the context menu works there too.
- **Returning from full screen leaves that image selected.**
- **Switching between thumbnails and details centres the current image** instead of
  leaving the view scrolled somewhere else.

### Added
- **`..` entry** at the top of both views to step up one folder.
- **CTRL+C / CTRL+V** put the selection on the Windows clipboard as real files (CF_HDROP),
  so it can be pasted in Explorer, and paste files copied in Explorer into this folder.
  Paste never overwrites silently - it adds `(2)`, `(3)` like Explorer.
- **Tools ▸ Cache** dialog: thumbnail cache on/off, size on disk, purge.
- **Help ▸ Keyboard shortcuts** page.

### Removed
- **"folder -> png"** toolbar button - Convert to... covers it.
- The cache checkbox, purge button and Database menu were folded into Tools ▸ Cache.

## 1.0.10 - 2026-12-02

### Fixed
- **"Auto" colour scheme on a bright system gave dark thumbnails**: tiles follow the
  theme actually in use now, not the selected mode.
- **Full screen is the image, nothing else.** No window frame, no toolbar, no hint strip.
  The frame is re-asserted every frame because Windows restored it on the transition, and
  `--fullscreen` showed the browser with its toolbar instead of the picture.

### Added
- **RETURN** opens the selected image full screen, and leaves full screen again.
- **PAGE UP / PAGE DOWN** walk the folder (the classic ACDSee keys).
- **SHIFT + cursor** extends the selection in both the thumbnail and details views.
- **Subfolders appear as tiles** in the thumbnail grid.
- **Captions scale with the thumbnails**, so the text stays readable when you zoom in.
- **Image properties dialog**: a preview with pixel size, file size, created and modified
  dates, and a second tab with the EXIF data that only appears when the file has any.
  It has a **Convert to...** button and **Remove EXIF**, which strips the EXIF block from
  a JPEG without touching the image data.

## 1.0.9 - 2026-12-01

### Fixed
- **Contact sheet, HTML gallery and Convert now follow the selection.** They operated on
  the whole folder regardless of what was marked.
- **The HTML gallery lists subfolders** instead of being a dead end, and raw files appear
  in it (they were excluded by the same file-list bug fixed in 1.0.8).
- **The gallery scroll bar sits at the pane edge** instead of hugging the last column.
- **Options ▸ Thumbnails** no longer caps the size at 256 px or shrinks a bigger setting
  when the dialog opens.
- **Full screen is only the image**: no window frame, no buttons.

### Added
- **Cancellable progress dialog** for contact sheet, gallery and conversion — a dimmed
  window with Cancel, also closable with ESC — instead of a status note in the toolbar.
- **Full-screen navigation and zoom**: arrow keys and wheel move between images,
  Ctrl+wheel and keypad +/- zoom.
- **"Enlarge smaller images to fill the window"** in Options ▸ Viewer.
- **Quality slider** for conversion (applies to JPEG; WebP is written losslessly).
- **About box** with the decoder list, version and settings path; the separate Plug-ins
  menu is gone.
- **Thumbnail/Details buttons** next to the colour scheme selector.
- **Remembered folder**: started without a parameter, DET_VIEW reopens the last directory.
- **Folder and drive icons** in the tree.

## 1.0.8 - 2026-11-30

### Added
- **Camera columns in the details view**: Camera, Lens, ISO, Aperture, Shutter and
  Focal, read from EXIF of both JPEG and TIFF-based raw files, sortable, off by default
  and enabled from the `columns` menu.
- **Pre-loading**: the two images either side of the current one are decoded in the
  background, so stepping through a shoot in full screen shows the picture instead of
  "loading" - the effect that made the classic viewer feel instant.
- `det_view.exe info` now prints the camera block as well.

### Fixed
- **RAW files did not appear in the browser at all.** The decoders handled them and the
  command line could open them, but the file-list filter did not include the raw
  extensions, so a folder of NEFs showed zero images.
- EXIF dates are shown as `2026-11-30 15:29` instead of `2026:11:30 15:29:33`, and very
  fast shutters read as milliseconds rather than `1/1600`.

## 1.0.7 - 2026-11-30

### Added
- **Format conversion** from the right-click menu (or Tools): PNG, JPG, BMP, GIF,
  TIFF and WEBP, with "to folder", overwrite or skip for existing files, and an option
  to remove the original after a successful conversion. Runs on a worker thread with
  the same progress and completion feedback as the contact sheet.
  PCX and TGA are no longer offered as targets — they are read-only now. DNG is not
  offered either: a DNG built from decoded RGB would carry none of the properties that
  make the format useful, so TIFF is the archival choice.

### Changed
- **Describe is no longer on the menus.** `descript.ion` is a legacy format from
  before EXIF/XMP; the reader stays so existing folders still show their descriptions
  in the Details view, but new descriptions are not written until there is a proper
  metadata editor.

## 1.0.6 - 2026-11-30

### Added
- **Details view**: the folder as a sortable list — Name, Size, Type, Modified,
  Image properties and Description — with a column chooser and the same selection as
  the thumbnail view, so culling survives switching between them.
- **The layout is remembered.** Theme, thumbnail size, visible panes, label toggle,
  system folders, fit mode, slide interval, contact sheet options, rename and lightbox
  templates, view mode and columns are written to
  `%APPDATA%\det_view\settings.txt` as you change them (at most once a second), not
  only on exit.
- **Current folder in the title bar.**
- **Contact sheet options**: thumbnail size, columns, images per sheet, file name with
  a `#` counter for several sheets, and output folder.
- **Folder renaming**: a new folder puts the cursor straight into its name (Enter keeps,
  Esc cancels), and folder rows have Rename on the right-click menu.

### Fixed
- **Mirror and flip-v only changed the first selected image**; they now act on the whole
  selection and report how many succeeded.
- **File > Open now opens a folder** (with a path dialog) instead of duplicating
  File > Preview, which still opens the selected image.
- **Contact sheet and HTML gallery froze the window with no feedback.** Both run on a
  worker thread now, show a spinner with what they are doing, and finish with a message
  naming the output file plus an `open` button that reveals it in Explorer. The gallery
  button is also called "HTML gallery" instead of "gallery".

## 1.0.5 - 2026-11-30

### Fixed
- **Captions under thumbnails were unreadable in the light theme** — dark grey text on
  a dark tile. Captions now contrast with the tile itself, with the file size line
  brightest since it is read first.
- **Black tiles in the light theme** looked blocky; tiles now follow the theme (light
  grey in light, near-black in dark) with a matching selection colour.
- **Scroll bar now sits at the window edge** like a normal Windows application, instead
  of floating inside the panel.

### Added
- **Third theme: "grey"** — a Photoshop-style mid grey, easier on the eye than
  near-black or white when judging photographs. Selectable in the toolbar and the View
  menu; `--theme dark|light|grey|auto` pins it at startup.
- **Lightbox rebuilt as a photo arranger**: thumbnails in rows and columns, each showing
  its position, filename and the name it will get, with Remove selected / OK / Cancel /
  Help. It reorders the **current selection** rather than the whole folder.
- **Double-click opens full screen** directly - no second key press to reach it.
- **Mouse wheel walks through images** in view and full-screen mode.
- **Thumbnails 33% larger by default** (150 px) and the size slider now goes to 384 px,
  for 4K screens. Ctrl+wheel resizes them as in other Windows apps.
- **ESC closes any dialog** - options, rename, the arranger - not only the viewer.

## 1.0.4 - 2026-11-30

### Fixed
- **Washed-out window on virtual graphics adapters.** The surface was being composited
  with partial alpha, letting the desktop through and making labels look grey on grey.
  The window is now explicitly non-transparent and the frame is cleared to a fully
  opaque colour.
- **Labels unreadable in light theme.** Thumbnail captions and secondary text used
  hardcoded greys; they now follow the active theme.

### Note
- VirtualBox and other VMs without DirectX 12 or Vulkan cannot create a WARP surface
  either, so on those machines the software-OpenGL download is the working option.

## 1.0.3 - 2026-11-30

### Fixed
- **Still-black window in VMs.** 1.0.2 fell back to WARP correctly, but only after a
  hardware adapter failed; on VMware/VirtualBox the lists include a virtual OpenGL
  adapter, so wgpu picked *that* and drew a black window. wgpu is now restricted to
  DirectX 12 / Vulkan / Metal, so the virtual GL adapter can never be chosen and the
  software DirectX device (WARP) is used instead.

## 1.0.2 - 2026-11-30

### Fixed
- **Black window / no window on machines without a GPU** (Windows Sandbox, VirtualBox
  and other VMs without 3D acceleration, RDP sessions). DET_VIEW now retries adapter
  selection with Windows' own software DirectX 12 device (WARP) when no hardware
  adapter exists. This needs no extra files, so the download stays small — the 33 MB
  software-OpenGL build is no longer the only way to run on such a machine.
- The console now says when the software device was selected, so a slow session is
  explained rather than mysterious.

### Changed
- Removed a leftover debug line that printed levels parameters at startup.

## 1.0.1 - 2026-11-30

### Fixed
- **No window on machines without a GPU.** Windows Sandbox, virtual machines and
  Remote Desktop sessions expose no DirectX 12 adapter and only OpenGL 1.1, so the
  app could not start at all. A software OpenGL (Mesa llvmpipe) placed next to the
  executable is now detected and used automatically, and a separate
  software-renderer download ships with it.
- Startup failures now explain themselves: instead of exiting silently, DET_VIEW
  reports both backend errors, names the likely environment and points at the
  software-renderer download. The CLI keeps working anywhere.

### Changed
- README states precisely what was studied against the original application rather
  than claiming an unqualified clean-room history.

## 1.0.0 - 2026-11-30

First public release.

### Viewing
- Folder browser with thumbnail grid, preview pane and full-screen view.
- Formats: JPEG, PNG, GIF, BMP, TIFF, WebP, ICO, TGA, PCX, DIB, DCX, PSD, Utah RLE.
- **RAW**: CR2, CR3, CRW, NEF, NRW, ARW, SRF, SR2, DNG, ORF, RW2, RAF, PEF, SRW,
  MRW, 3FR, ERF, MEF, MOS, X3F. Decoded via dcraw when available, otherwise the
  built-in rawler path, otherwise the embedded JPEG preview. Thumbnails always use
  the embedded preview so large folders stay fast.
- Lossless JPEG rotation through the EXIF orientation tag — pixels are never
  re-encoded, so repeated rotations do not change the file size or quality.
- Gallery mode (both side panes hidden, size / dimensions / filename under each
  thumbnail) and full-screen review on a black canvas.

### Working with files
- Multi-selection (Ctrl+click, Shift+click, Ctrl+A) with batch rotate, delete,
  copy and move.
- Rename series dialog: template with a run of `#` for a running number (the run
  length sets the zero padding, so `#` gives 1,2,3 and `###` gives 001,002,003)
  and `*` for the original name, with a live old/new name preview.
- Auto-refresh when files appear in the open folder, and drag-and-drop copy into
  the folder being viewed.
- System folders ($RECYCLE.BIN, System Volume Information) hidden by default.
- Per-user file associations, no administrator rights required.

### Adjustments
- Levels, gamma, brightness and contrast with live preview.
- Adjustments are per image: selecting another picture starts from neutral.
- "Reset all" returns every slider to its default in one click.

### Tools
- Contact sheet, HTML gallery, lightbox ordering, batch convert, batch rename,
  wallpaper, thumbnail cache (stats / verify / purge).

### Platform
- Statically linked C runtime: the binaries need no Visual C++ redistributable.
- Colour output is colour-managed and rotation respects EXIF orientation, so
  portrait shots from a Nikon D800 display correctly.

### Known gaps
- No printing, no TWAIN/camera import, no image database, no Recycle Bin delete.
- Options dialog covers Thumbnails, Viewer, Slide Show and Display only.
