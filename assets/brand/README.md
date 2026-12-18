# Soundcrate brand

A wooden record crate with its lid swung open and three records coming out of
it. Each label shows a kind of sample: a loop, a one-shot and a wave. The first
"o" of the name is drawn as a record, in the letters' own colour. Flat colours
only: no gradients, glows or shadows.

| File | Use |
|---|---|
| `soundcrate-icon.svg` | The app icon, 1024 x 1024. |
| `soundcrate-icon-small.svg` | A simpler icon for 16 to 48 px: plain labels, fewer slats, no handle. |
| `soundcrate-mark.svg` | The crate and records alone, with no tile behind them. |
| `soundcrate-logo.svg` | Crate and name, dark text, for light backgrounds. |
| `soundcrate-logo-dark.svg` | Crate and name, light text, for dark backgrounds. |
| `social-preview.png` | 1280 x 640 card for the GitHub repository (Settings, Social preview). |

| Colour | Hex |
|---|---|
| Ink | `#1C1A17` |
| Paper | `#F2E9DA` |
| Teal (icon tile) | `#1F6F66` |
| Green (labels) | `#8FD43A` |
| Wood | `#E0822F`, `#F19D4C`, `#F7C27E` |

All of it, and the app icons in `assets/icons/`, comes from
`scripts/make-icons.py`. Change the drawing there and run it again rather than
editing the files by hand:

```sh
pip install cairosvg pillow fonttools brotli
python scripts/make-icons.py --font path/to/Unbounded-Black.ttf
```

The name is set in Unbounded Black and turned into outlines, so the SVGs
don't need the font. Unbounded is © 2022 The Unbounded Project Authors, under
the SIL Open Font License 1.1 ([UNBOUNDED-OFL.txt](UNBOUNDED-OFL.txt)).

The app window uses the same colours (`desktop/src/theme.rs`): ink for the
background, paper for the text, the crate's wood for the accent and the label
green for AI suggestions. The installer pictures in `packaging/` come from
these files through `scripts/make-installer-art.py`; run it after
`make-icons.py`.
