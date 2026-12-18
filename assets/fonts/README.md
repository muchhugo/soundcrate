# Soundcrate Sans

The typeface the app draws all its text with. It's built into the program
(`desktop/src/fonts.rs`), so every system shows the same letters and the app
never depends on what fonts a computer has.

It is [IBM Plex Sans](https://github.com/IBM/plex) 2.0.0 (Regular, SemiBold
and Bold) by IBM, under the SIL Open Font License 1.1 ([OFL.txt](OFL.txt)).
"Plex" is a Reserved Font Name, so these copies, unpacked from the WOFF2 files
of the `@ibm/plex-sans` npm package into TTF, carry their own family name,
Soundcrate Sans. Only the name records changed; the letters are IBM's.

To make them again: unpack each `IBMPlexSans-<weight>.woff2` with fontTools,
set name IDs 1, 3, 4, 6 and 16 to the Soundcrate Sans names, and save as
`SoundcrateSans-<weight>.ttf`.
