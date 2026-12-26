<div align="center">
<img src="data/icons/256x256/io.github.irondead5.Vetrata.png" width="128" alt="">

# Vetrata

**See photos and videos all at once**

English · [Español](README.es.md)
</div>

![Vetrata showing several photos and videos](data/screenshots/mosaic.png)

A picture and video viewer for GNOME that shows many files at the same time, tiled in
the style of bspwm. *Vetrata* is Italian for “stained-glass window”. Built with
[gtk-rs](https://gtk-rs.org/) (GTK 4 and libadwaita).

```sh
vetrata photo.heic video.mkv ~/Pictures   # mix files and folders
```

You can also drag files in, or use “Open With”. There is only one window: whatever you
open next joins the mosaic.

## How tiles are laid out

- A new file splits the focused tile along its longest side, like bspwm does.
- When you open several at once, the largest tile is always the one split, so none ends up tiny.
- A folder opens its first 12 files; press `N` and `P` to go through the rest.
- Every video has its own volume and mute button, and changing focus never touches them.
  `Shift+M` leaves only the focused one sounding.
- Videos loop.

## Shortcuts

| Key | Action |
| --- | --- |
| Arrows or `H J K L` | Focus the neighboring tile |
| `Shift` + arrows | Swap with the neighbor |
| `Ctrl` + arrows | Resize |
| `Tab` / `Shift+Tab` | Next / previous tile |
| `F` or double click | Show only the focused tile |
| `T` / `B` | Rotate the split / equalize sizes |
| `Q` or `Ctrl+W` | Close the tile (the file is not deleted) |
| `N` / `P` | Next / previous file in the folder |
| Wheel, `+`, `-`, `0` | Zoom |
| `C` / `R` | Fill the tile / rotate 90° |
| `Space` / `Shift+Space` | Pause one / all |
| `,` / `.` | Back / forward 5 s |
| `M` / `Shift+M` / `A` | Mute / hear only this one / mute or unmute all |
| `Ctrl+O` / `Ctrl+Shift+O` | Open files / folder |
| `F11`, `?` | Fullscreen, help |

## Arranging with the mouse

While you drag a tile, a preview shows where it will land:

| Drop on… | Result |
| --- | --- |
| The center of another tile | They swap |
| The top or bottom of another tile | It goes there, 1 column wide |
| The left or right of another tile | It goes there, 1 row tall |
| The edge of the window | It takes the full row or column |

Before letting go, the wheel, `+`/`-` or a number from 1 to 9 change how many columns (or
rows) it takes. It can span adjacent tiles whose edges line up. `Esc` cancels.

Drag a gap to resize. While zoomed in, dragging moves the picture; to move the tile, grab
it by its title bar.

## Formats

- **Video and audio:** GStreamer with its FFmpeg plugin (`gst-libav`), the same codec
  library VLC uses, with GPU decoding where available.
- **Pictures:** glycin, GNOME's image loader. Whatever it does not know goes to FFmpeg
  and finally to ImageMagick (camera RAW, XCF…).

## Installing

```sh
./install.sh
```

Copies the program to `~/.local`, without sudo. Your default apps are left alone.

## Building

On Fedora:

```sh
sudo dnf install cargo make gettext gtk4-devel libadwaita-devel gstreamer1-devel \
    lcms2-devel libseccomp-devel
make
sudo make install      # into /usr/local; PREFIX and DESTDIR can be changed
```

Running it needs `glycin-loaders`, `gstreamer1-plugin-gtk4`, `gstreamer1-plugin-libav`,
`gstreamer1-plugins-bad-free` and `gstreamer1-plugins-ugly-free`; `ffmpeg` and
`ImageMagick` are optional. On Fedora, H.264 and HEVC also need
`libavcodec-freeworld`, from [RPM Fusion](https://rpmfusion.org/Configuration).

The app uses GTK's OpenGL renderer because the Vulkan one crashes on NVIDIA with many
videos. Set `GSK_RENDERER` to change it.

## Translating

Available in Catalan, Chinese (Simplified), English, French, German, Italian, Japanese,
Portuguese (Brazil and Portugal) and Spanish. To fix a language, edit `po/<language>.po`.
To add one, list it in `po/LINGUAS`, create it with
`msginit -i po/vetrata.pot -l <language> -o po/<language>.po` and try it with `make data`.
After changing texts in the code, `make pot` updates every catalog.

## License

[GPL-3.0-or-later](LICENSE). The photos and videos in the screenshots are NASA's; see
[their credits](data/screenshots/CREDITS.md).
