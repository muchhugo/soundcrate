<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/soundcrate-logo-dark.svg">
    <img src="assets/brand/soundcrate-logo.svg" alt="Soundcrate" width="440">
  </picture>
</p>


A sample browser for the sounds already on your computer, in the spirit of
Splice: point it at your sample folders and it sorts them by type (kick, snare,
loop, one shot), key, tempo and genre, finds sounds that are alike, plays them
on click and lets you drag them straight into your DAW.

[Leia em português](README.pt-BR.md)

## What it does

- **Library**: add any number of sample folders. Soundcrate scans them, keeps
  watching for new files, notices files that moved, and copes with a drive
  that isn't plugged in.
- **Reads the names**: instrument, loop or one shot, BPM, key, genre and pack
  from file and folder names (`FBR_Kick_01.wav`, `Dark_Melody_140_Am.wav`),
  in English and Portuguese.
- **Listens**: measures length, BPM, key, root note, loudness and brightness,
  and with the AI model, turns every sound into a vector.
- **Similar sounds**: the ≈ button lists the closest sounds in the whole
  library; a sound the AI hasn't reached yet is heard on the spot.
  You can also search by a phrase ("dark dry kick", "lofi piano loop") or drop
  any audio file on the window to find sounds like it.
- **Suggests labels**: sounds with no name to go by get an instrument and
  genre from their nearest labelled neighbours, marked as a suggestion with
  how sure it is. Every label can be corrected, and corrections win.
- **Browse**: a plain black and white screen laid out like Splice's, light or
  dark (or following the system), with a sidebar, a list of sounds with a short
  waveform on each row, and filter buttons along the top, each opening its own
  menu: type with counts, BPM as a range or one exact tempo (optionally with
  half and double time), key with sharps or flats and compatible keys,
  instrument and genre. Sort from the menu or by clicking a column, either way
  round, or shuffle. Each row's ⋯ menu adds it to a collection, fixes its
  type, instrument or genre, and shows it in its folder. Back and forward
  buttons, favorites, collections, recent and duplicates, a settings page and
  an About page. On a Mac, the menu bar has About, Settings, the views, theme,
  language and playback.
- **Packs**: Soundcrate works out which folders are packs, also inside a
  folder that holds many packs (a label's folder, Splice's `sounds/packs`,
  a "Drum Kits" folder). Folders such as `Drums`, `Loops` or `140 BPM` stay
  parts of their pack. Packs show in a grid with their cover. The cover is the image that came with the pack
  (`cover.jpg`, `artwork.png`, an image named like the pack, or one in an
  `Artwork` folder); packs without one get their initials on a flat colour.
  Click a pack's name or cover on any row to open its page, with its
  samples and filters that count only that pack.
- **Preview and drag**: plays on click, with the waveform in the player at the
  bottom. Click the waveform to jump there, set the volume beside it, or drag
  across the waveform to keep a section, or turn on "In project" to hear and drag a copy
  in your project's key and tempo. Drag any row, or the prepared copy, into
  Ableton Live, FL Studio or any DAW.
- **Light on the computer**: the analysis runs at a light pace by default
  (Settings can make it fast), pauses on battery, and keeps about 3 KB per
  sample on disk. Your samples stay where they are.
- **Private**: everything stays on your computer. No account. The app goes
  online only once, to download the AI model, and checks every file.
- **Languages**: Portuguese, English and Spanish.

## Download

Soundcrate runs on macOS on Apple silicon (M1 or newer) and 64-bit Windows.
Each version is published on the
[Releases](https://github.com/muchhugo/soundcrate/releases) page.

### Mac

1. Download `Soundcrate-x.y.z-mac-apple-silicon.dmg` from the latest release.
2. Open it and drag **Soundcrate** into the **Applications** folder in the
   window that opens.
3. The first time, macOS says it can't verify the developer, because the app
   isn't signed with a paid Apple account. Try to open it once and close the
   warning. Then go to **System Settings › Privacy & Security**, scroll to the
   bottom and click **Open Anyway**. You do this once per version.

### Windows

1. Download `Soundcrate-x.y.z-windows-x64-setup.exe` and double-click it.
2. The installer isn't signed, so Windows may show the blue SmartScreen
   window. Click **More info**, then **Run anyway**.
3. It installs for your user, with no admin prompt, and adds Soundcrate to the
   Start menu.

### First start

The first time, Soundcrate downloads the AI model (about 780 MB) and checks
it; the bottom bar shows the progress. Until it finishes, everything works
except similar sounds, phrase search and label suggestions. Then add your
sample folders and let it analyse. It works while you browse.

To remove it, drag Soundcrate from Applications to the Trash on a Mac, or
uninstall it from **Settings › Apps** on Windows. The Windows uninstaller asks
whether to delete the entire default `%APPDATA%\Soundcrate` data folder,
including your library, downloaded model and cached pack covers. Files outside
that folder are not removed. Silent uninstall keeps the data.

Builds from source or from CI don't download the model. Unzip the
`Soundcrate-models` artifact from a green CI run (or the model files from a
release) and choose that folder in **Settings › AI model**.

## Model

[`laion/larger_clap_music`](https://huggingface.co/laion/larger_clap_music),
a CLAP model trained on music, released under Apache-2.0. Its audio and text
halves are exported with `models/export_clap.py` and
`models/export_clap_text.py` into ONNX files; the mel spectrogram is inside
the audio graph, so the app only decodes, resamples and pads.

## Layout

- `core/`: the engine in Rust: decoding, analysis (BPM, key, loudness),
  name reading, the SQLite library with full-text search, folder scanning,
  CLAP through ONNX Runtime, similar-sound search and label suggestions, and
  pitch and tempo changes. `soundcrate` is its command line for tests.
- `desktop/`: the GPUI app.
- `models/`: Python scripts that export the model and check the Rust output
  against it. They are only for development; the app does not need Python.
- `assets/`: the icon and logo. `assets/brand/` has the drawings as SVG and
  `assets/icons/` the app icons built from them by `scripts/make-icons.py`.
  `assets/fonts/` has the app's typeface and `assets/ui/` the window's icons.
- `packaging/`: the Mac disk image window and the Windows installer script,
  with pictures drawn by `scripts/make-installer-art.py`.
- `scripts/mac-app.sh` and `scripts/mac-dmg.sh`: pack the macOS app and put
  it in a disk image.

## Building

```sh
cargo test -p soundcrate_core                    # engine
cargo run -p soundcrate-desktop -- ~/Samples     # app, adding a folder
```

On Linux the app needs the X11, Wayland, Vulkan, fontconfig and ALSA
development packages (see `.github/workflows/ci.yml`). Set `SOUNDCRATE_DATA`
to keep a test library apart from your own.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for how to build, test and send a change,
and [SECURITY.md](SECURITY.md) to report a security problem. The project's rules
are in [docs/engineering](docs/engineering/DEVELOPMENT-STANDARDS.md).

## License

MIT. GPUI is Apache-2.0; the CLAP weights are Apache-2.0. The logo's lettering
is drawn from Unbounded, and the app's typeface, Soundcrate Sans, is IBM Plex
Sans renamed; both are under the SIL Open Font License 1.1.
