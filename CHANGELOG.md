# Changelog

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
