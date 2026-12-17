Português: [SECURITY.pt-BR.md](SECURITY.pt-BR.md)

# Security

Soundcrate opens folders full of audio files that came from many places, so a
file that makes it crash, or a flaw that makes it touch your files, is taken
seriously.

## Supported versions

Soundcrate 0.1.0 is a test build from CI and has no release yet. Fixes go to
`main`.

## How to report

Don't post the details in a public issue. Open an [issue](https://github.com/muchhugo/soundcrate/issues/new)
saying only that you found a security problem and on which system (macOS,
Windows or Linux), and we'll agree on a private way to talk.

It helps a lot to know:

- the commit or build you used and your system version;
- what happens and what should happen;
- the steps to reproduce it, ideally with a small test file rather than your
  real library.

## What counts as a security problem

- Soundcrate writing, moving or deleting any of your files. It only reads them.
- An audio file that makes the app crash, hang, use memory without limit or
  run code.
- A file name or folder (symlink, junction, odd characters) that makes a drag
  hand another app a different file than the one shown.
- The app reaching the network. It makes no network calls; only the build
  downloads ONNX Runtime and the model scripts download the weights.
- A file in the model folder that makes the app run code. Only use the
  `Soundcrate-models` download from this repository's CI, or files you
  exported yourself with `models/`.

## What protects you today

- **Read only.** Scanning a folder lists files and reads them for playback and
  for the model. Nothing in the code opens a sample for writing.
- **Hidden files are skipped,** including macOS `._` files.
- **Audio decoding is done in Rust** with symphonia, rubato and rodio. A file
  that fails to decode should only give an error for that file; if one crashes
  the app instead, please report it.
- **No links or file types.** The window registers no URL scheme and no file
  type, so no web page or file can start Soundcrate or send it data.
- **The build:** GitHub Actions jobs read the repository with
  `persist-credentials: false` and the workflow only has read permission.
  Rust dependencies are locked (`--locked`) and Python packages are pinned.
- **Mac test build:** ad-hoc signed, not notarized. macOS will warn when you
  open it.

## Known limits

- The model file isn't checked against a hash yet. Phase 1 will ship one fixed
  file and check it before loading.
- The Mac and Windows test builds aren't signed with a paid certificate.
