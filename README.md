# DET_VIEW

A fast 64-bit image browser and viewer for Windows, built for photographers who
still want the speed of the classic browsers — folder tree, thumbnail grid, quick
full-screen review — on modern hardware and modern formats.

![DET_VIEW browser window](docs/img/browser.png)

## Why

The workflow ACDSee 3.1 had 25 years ago is still the fastest way to cull a shoot:
open the folder, look at the grid, double-click, arrow through, mark the keepers.
This is a new implementation of that workflow: no installer, no plugins, no
30-second startup, and it runs at the speed of the current machine instead of a
2001 one.

Measured on a Ryzen 9 5900X (12 cores, 24 threads) over 60 images:
**1975 images/second** (8.0x the single-threaded rate), and a 150-image folder opens
instantly on the second visit thanks to the thumbnail cache.

## Features

- **Formats**: JPEG, PNG, GIF, BMP, TIFF, WebP, ICO, TGA, PCX, DIB, DCX, PSD,
  Utah RLE — plus **RAW**: CR2, CR3, NEF, ARW, DNG, ORF, RW2, RAF, PEF, SRW and more.
- **Lossless JPEG rotation**: the EXIF orientation is rewritten instead of
  re-encoding, so repeated 90 degree turns never degrade the file or change its size.
- **Gallery mode**: hide both side panes and use the whole window for thumbnails,
  with size / dimensions / filename under each image.
- **Multi-selection** with batch rotate, delete, copy, move, and **Rename series**
  (`###` for a running number, `*` for the original name).
- **Full screen** review on a black canvas, arrow keys to move, Esc to leave.
- **Levels and tone** sliders with live preview, applied per image, plus reset.
- **Auto-refresh** and drag-and-drop copy into the folder you are viewing.
- **Tools**: contact sheet, HTML gallery, lightbox ordering, batch convert,
  wallpaper, thumbnail cache management.
- Per-user **file associations** with no administrator rights.

## RAW

RAW files are decoded three ways, in order:

1. **dcraw**, if `dcraw.exe` sits next to the app or on `PATH` — the reference
   decoder photographers already trust. Best quality, every format dcraw knows.
2. **rawler** (built in, MIT/Apache-2.0) — full demosaic, no external binary, so the
   app works on a clean machine out of the box.
3. The camera's **embedded JPEG preview** — instant fallback, also what thumbnails
   use so a folder of 200 raws stays responsive.

## Install

Download the zip from [Releases](https://github.com/RetroUpgrade-YouTube/det_view/releases),
unzip anywhere, run `det_view-gui.exe`. Nothing is installed and nothing is written
to the registry unless you ask for file associations.

The binaries are built with a statically linked C runtime, so they need no Visual
C++ redistributable — that matters on a clean Windows install.

### If no window appears

Windows Sandbox, virtual machines without 3D acceleration and Remote Desktop
sessions expose no hardware DirectX adapter and only OpenGL 1.1. DET_VIEW handles
this by retrying with Windows' built-in software DirectX device (WARP) when no
hardware adapter exists — no extra files, no flags, and the console says when it
happened.

If that is still not enough, there is a **software-renderer download** that ships a
software OpenGL (Mesa llvmpipe) beside the exe, which is picked up automatically.
It is larger and slower; try the normal download first. `--glow`, `--wgpu` and
`--verbose` force a backend or show which one was chosen. The command line tool
works on every machine either way.

## Command line

```
det_view.exe bench <folder>             decode speed, 1 thread vs all cores
det_view.exe info <file>                dimensions and decode time
det_view.exe convert <in> <out>         format conversion, --depth for colour reduction
det_view.exe rotate <file> --deg 90     lossless for JPEG
det_view.exe levels <in> <out> --gamma 1.2 --brightness 10
det_view.exe sheet <folder> <out.png>   contact sheet
det_view.exe html <folder> <out.htm>    gallery
det_view.exe batch-rename <folder> --prefix photo_ --dry
det_view.exe cache <stats|verify|purge>
```

## Build

```
cargo build --release
```

Rust 1.75+ with the MSVC toolchain. `.cargo/config.toml` enables the static CRT.

## Testing

```
cargo test
```

Over a hundred test cases cover the decoders, the EXIF rotation table, the levels
maths, the gallery and lightbox templating, and the cache.

## Credits

**Detlef Amend** — beta testing and product direction. Most of the usability in this
program started as his bug report: tools that ignored the selection, a right-click that
acted on the wrong file, "full screen" that still had a frame around it, the rename a new
folder should offer, the details view with camera data, the conversion dialog. He also
brought the photographer's view of what the program is for, which is not visible in any
feature list.

## Licence

MIT — see [LICENSE](LICENSE). Third-party crates keep their own licences; `dcraw`
is not bundled, it is only used if you already have it.

## Provenance

All of the code here is original Rust. The decoders, the thumbnail cache, the EXIF
rotation and the file operations are written from published format specifications.

Some behaviour was studied against the original program in order to match its
results — how the rename template expands `#` runs and `*`, how a contact sheet is
laid out, how `descript.ion` is parsed. Those modules reproduce observed behaviour;
no source code from any commercial product is included or was copied.

If you need a repository with no connection to that analysis at all, the four
modules named above are the ones to review.

## Status

Version 1.0.2. Known gaps: no printing, no TWAIN/camera import, no image database,
no Recycle Bin delete, and RAW paused on dcraw or the embedded preview if rawler
does not know a particular camera.
