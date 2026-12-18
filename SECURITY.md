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
- The app reaching the network for anything other than downloading the model
  files from this repository's release, or sending anything about you or your
  samples anywhere.
- A model download that the app accepts though it doesn't match the SHA-256
  built into the app.
- A file in the model folder that makes the app run code. Only use the model
  from this repository's releases or CI, or files you exported yourself with
  `models/`.

## What protects you today

- **Read only.** Scanning a folder lists files and reads them for playback and
  for the model. Nothing in the code opens a sample for writing.
- **Hidden files are skipped,** including macOS `._` files.
- **Audio decoding is done in Rust** with symphonia, rubato and rodio. A file
  that fails to decode should only give an error for that file; if one crashes
  the app instead, please report it.
- **No links or file types.** The window registers no URL scheme and no file
  type, so no web page or file can start Soundcrate or send it data.
- **The model download is checked.** Release builds carry the SHA-256 and
  size of each model file. The app downloads them over HTTPS from the GitHub
  release only when the default model folder is missing a file, and throws
  away any file that doesn't match. It downloads nothing else.
- **The build:** GitHub Actions jobs read the repository with
  `persist-credentials: false`. Only the job that publishes a release can
  write, and it runs only when someone starts the Release workflow or pushes a
  version tag.
  Rust dependencies are locked (`--locked`) and Python packages are pinned.
- **Mac test build:** ad-hoc signed, not notarized. macOS will warn when you
  open it.

## Known limits

- The Mac and Windows test builds aren't signed with a paid certificate.
