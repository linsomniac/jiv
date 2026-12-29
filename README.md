# jiv

A keyboard-driven image viewer and editor for Linux, macOS and Windows. It is a spiritual
successor to John Bradley's [xv](http://www.trilon.com/xv/), by way of
[pxv](https://github.com/linsomniac/pxv).

https://github.com/user-attachments/assets/68e685d0-ab21-4790-9651-5cc40733fcc9

```sh
jiv photo.jpg          # one picture
jiv *.jpg ~/Photos     # several, and everything in a folder
jiv                    # asks what to open
jiv --fullscreen --slideshow=10 ~/Photos
```

Press `?` for all keys, or right-click for the menu.

## Installing

**macOS, Apple silicon or Intel:** with [Homebrew](https://brew.sh):

```sh
brew tap linsomniac/jiv https://github.com/linsomniac/jiv
brew install linsomniac/jiv/jiv
```

`brew upgrade` then brings new releases.

For the other systems, each [release](https://github.com/linsomniac/jiv/releases) has files for
64-bit Intel/AMD machines.

**Ubuntu 22.04 and Debian 12, or newer:** the `.deb`.

```sh
sudo apt install ./jiv_*_amd64.deb
```

**Windows:** the `windows-x86_64.zip`. Unpack it and run `jiv.exe`; nothing needs installing. It is
not signed, so Windows may ask before the first start.

**NixOS:** the repository is a flake, which builds from source:

```sh
nix run github:linsomniac/jiv -- photo.jpg       # try it
nix profile install github:linsomniac/jiv        # keep it
```

To skip the compiling, first load the prebuilt `nixos-x86_64.nar.zst` of the same release, then
name that release, for example `github:linsomniac/jiv/v0.9.0`:

```sh
zstd -dc jiv-*-nixos-x86_64.nar.zst | sudo nix-store --import
```

## Edits never cost quality

jiv never edits pixels. It keeps a *recipe* (crop, size, rotation, colors) and always computes the
result from the original file, both on screen and when saving:

- Shrink to 10%, then double: you get a true 20%, not a blown-up 10%.
- Crop a shrunken picture and enlarge it: the detail comes back from the original.
- Drag a slider to black and back: nothing is lost.
- Undo is unlimited, and edits are remembered per picture while you move through the list.

When you overwrite a file, what was written becomes the new original.

## Colors

The color window (`e`) has a live histogram and five tabs:

- **Basic**: exposure, contrast, highlights and shadows; warmth, tint, vibrance, saturation and hue;
  sharpening and blur. *Auto* finds a good start for the light, and *Pick a neutral spot* takes a
  color cast away with one click on something gray. Double-click a name to reset its slider.
- **Color**: a wheel each for shadows, midtones and highlights, to tint them or change their
  brightness; and hue, saturation and brightness for each of eight colors. *Pick from the picture*
  finds the one that a click lands on.
- **Levels** for all channels or each one, with automatic levels and eyedroppers for the black,
  gray and white points.
- **Curves** for all channels or each one. *Equalize* makes an ordinary curve you can then change.
- **Looks**: everything set in this window, kept under a name to use on other pictures. Each is
  shown as it would look on the current one.

To give several pictures the same colors, press `Y` on the first and `P` on each of the others.

Looks are small text files, which can be shared or changed by hand. They are in `jiv/looks` in the
folder for settings: `~/.config` on Linux, `~/Library/Application Support` on macOS, `%APPDATA%` on
Windows.

Nothing is cut off between the steps: what Exposure made too bright can be brought back with
Highlights, or in Levels or Curves. Exposure and white balance work on light as a camera would, and
saturation and hue leave the brightness alone.

16-bit pictures keep their precision all the way through.

## Drawing

`d` opens the tools: freehand, lines, arrows, rectangles, ellipses, a highlighter and text. `1`
selects a shape to move, restyle or delete it; double-click a text to change it.

There is no "Done": every shape is an edit like any other, and can still be changed until the file
is overwritten. Shapes follow later crops and rotations, and stay sharp at any size.

Text can be in any script your fonts have, but right-to-left and joined scripts such as Arabic are
not laid out properly yet.

## Metadata

The info window (`i`) shows what the file says about the picture. Caption, artist, copyright, date,
camera, lens and location can be changed there; each change can be undone like any other edit.
Empty a field to remove it. Locations can be typed as `40.5, -105.25` or `40°30'N 105°15'W`.

Metadata is **removed** on saving unless you keep it. If you changed some, the save window suggests
keeping it, but without the location unless you typed that yourself. JPEG, PNG and WebP files can
hold metadata.

*Anonymize* in the info window removes who, where and when: names, captions, places, dates, serial
numbers, and everything jiv does not know to be harmless. Camera, lens and exposure stay. It cannot
change the file name, or what can be seen in the picture.

A JPEG whose picture you did not change is saved without compressing it again, so a new caption
costs no quality.

## The screen is not the picture

Zooming and window size never affect what is saved. A 4K picture on a Full HD screen saves as 4K.
To save what you see instead, tick **Match screen resolution** when saving (`Ctrl+M`).

## Keys worth knowing

| Key | |
|---|---|
| `Space` / `Backspace` | next / previous picture |
| `b` | thumbnails: arrows and `Enter` |
| `f` `s` | full screen, slideshow; `+` and `-` change its pace |
| `<` `>` `,` `.` | zoom by half, double, 10% |
| `n` `m` `M` | 1:1, shrink to fit, fill the screen |
| `r` | resize: type `50%`, `800x600`, `800` or `x600` |
| `S` | start a selection; arrows move it, `Shift` resizes, `Ctrl` goes by 10 |
| `c` `A` `U` | crop, autocrop, uncrop |
| `t` `T` `h` `v` | rotate right, left; flip horizontally, vertically |
| `e` | color window |
| `Y` `P` | copy the colors, use them on another picture |
| `i` `I` | image info; `I` starts typing a caption |
| `d` `1` … `8` | draw; the numbers choose the tool |
| `u` `Ctrl+R` `R` | undo, redo, back to the original |
| `y` `p` | copy the result, paste an image |
| `Ctrl+S` `q` | save, quit |

On macOS, use `Cmd` for `Ctrl`.

## Coming from pxv

The keys of pxv 1.0.6 do the same here, except:

- `U` takes back the crop but keeps later edits.
- The arrow keys move the selection while there is one.
- The color window has no Apply button, because there is nothing to bake in. Exposure takes the
  place of Brightness, Warmth and Tint that of Red, Green and Blue, and Gamma is in Levels. The same
  numbers do not give the same picture as in pxv.
- Drawing has no Done or Cancel. Shapes stay changeable, and lie over the color adjustments.
- Changed metadata is kept on saving by default; pxv drops it unless you tick a box.
- "Grab" is gone. Paste a screenshot with `p` instead.

## Files

Reads and writes PNG, JPEG, TIFF, WebP, GIF, BMP, PPM/PGM, ICO, QOI and TGA. PBM is read only. WebP
is written losslessly, and of an animation only the first frame is shown. 16-bit PNG and TIFF stay
16-bit.

Color profiles are kept wherever the format has room for them.

## Building

```sh
cargo build --release      # result: target/release/jiv
nix run                    # NixOS, from a git checkout
```

To work on it under NixOS, use `nix develop`. Run `cargo test`, `cargo clippy --all-targets`
and `cargo fmt` before committing.

To release, set the version in `Cargo.toml`, run `cargo check` so `Cargo.lock` follows, push, and
publish a GitHub release tagged `v` plus that version. The workflow attaches the files and points
Homebrew at them.

## License

[CC0 1.0](LICENSE): public domain, as far as the law allows.
