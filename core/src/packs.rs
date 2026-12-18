//! Works out which folder is a sample pack.
//!
//! Libraries are nested in many ways. A folder the user adds may be one pack
//! (`Trap Essentials/Drums/Kicks/...`), a pile of packs (`Drum Kits/Pack A`,
//! `Drum Kits/Pack B`), or a pile of piles (`Vendor/Pack A/One Shots/...`).
//! Folders named after what's in them (`Drums`, `Loops`, `One Shots`, `140
//! BPM`) are parts of a pack, never packs of their own. A folder is a pile of
//! packs when two or more of its folders look like packs themselves: they
//! have a cover, folders such as `Drums` or `Loops`, or a name like "Kit",
//! "Pack" or "Vol". A name such as "Drum Kits" or "Sample Packs" says the
//! same. A folder with its own cover is a pack unless its folders have covers
//! too.

use std::collections::{BTreeMap, HashMap};

use crate::tags;

/// What the walk saw in one folder.
#[derive(Debug, Default, Clone)]
struct Dir {
    /// Audio files right in this folder.
    audio: usize,
    /// Audio files anywhere below it, itself included.
    audio_below: usize,
    /// It holds an image, which is most likely the pack's cover.
    image: bool,
    children: Vec<String>,
}

/// The folders of one library folder, as a scan walks them. Paths are
/// relative to the library folder, with `/` between parts; "" is the library
/// folder itself.
#[derive(Debug, Default, Clone)]
pub struct Tree {
    dirs: BTreeMap<String, Dir>,
}

/// Words of a folder that only say what kind of sounds it holds.
const PART_WORDS: &[&str] = &[
    "drum",
    "drums",
    "loop",
    "loops",
    "one",
    "shot",
    "shots",
    "oneshot",
    "oneshots",
    "os",
    "sample",
    "samples",
    "sound",
    "sounds",
    "sfx",
    "fx",
    "kit",
    "kits",
    "construction",
    "midi",
    "stem",
    "stems",
    "preset",
    "presets",
    "wav",
    "wavs",
    "aif",
    "aiff",
    "audio",
    "mp3",
    "full",
    "mix",
    "mixed",
    "dry",
    "wet",
    "processed",
    "unprocessed",
    "tempo",
    "bpm",
    "bpms",
    "misc",
    "extra",
    "extras",
    "bonus",
    "fill",
    "fills",
    "roll",
    "rolls",
    "melody",
    "melodies",
    "melodic",
    "chord",
    "chords",
    "riser",
    "risers",
    "impact",
    "impacts",
    "transition",
    "transitions",
    "texture",
    "textures",
    "atmosphere",
    "atmospheres",
    "ambience",
    "foley",
    "chop",
    "chops",
    "phrase",
    "phrases",
    "hook",
    "hooks",
    "top",
    "tops",
    "groove",
    "grooves",
    "break",
    "breaks",
    "breakbeat",
    "breakbeats",
    "and",
    "e",
    "y",
    "the",
    "of",
    "de",
    "do",
    "da",
    "dos",
    "das",
    "with",
    "com",
    "free",
    "open",
    "closed",
    "hi",
    "low",
    "high",
    "major",
    "minor",
    "maior",
    "menor",
    "sons",
    "amostras",
    "efeitos",
    "baterias",
    "melodias",
    "vocais",
    "graves",
    "bases",
    "base",
];

/// Words of a folder name that say it holds several packs.
const PILE_WORDS: &[&str] = &[
    "packs",
    "kits",
    "collection",
    "collections",
    "bundle",
    "bundles",
    "library",
    "libraries",
    "vault",
    "pacotes",
    "colecao",
    "colecoes",
];

/// Words of a folder name that say it is one pack.
const PACK_WORDS: &[&str] = &[
    "pack", "kit", "vol", "volume", "edition", "ep", "pacote", "series",
];

fn parent_of(dir: &str) -> Option<&str> {
    if dir.is_empty() {
        None
    } else {
        Some(dir.rsplit_once('/').map_or("", |(p, _)| p))
    }
}

fn last_part(dir: &str) -> &str {
    dir.rsplit_once('/').map_or(dir, |(_, n)| n)
}

fn is_part_word(w: &str) -> bool {
    w.len() <= 1
        || w.chars().all(|c| c.is_ascii_digit())
        || PART_WORDS.contains(&w)
        || tags::INSTRUMENTS
            .iter()
            .any(|(id, syn)| *id == w || syn.contains(&w))
}

/// A folder named only after what it holds, maybe after the pack's own name:
/// "Drums", "One Shots", "140 BPM", "Trap Essentials - Loops".
fn is_part(name: &str, parent: &str) -> bool {
    let parent_words = tags::words(parent);
    let w: Vec<String> = tags::words(name)
        .into_iter()
        .filter(|w| !parent_words.contains(w))
        .collect();
    w.iter().all(|w| is_part_word(w))
}

fn has_word(name: &str, list: &[&str]) -> bool {
    tags::words(name).iter().any(|w| list.contains(&w.as_str()))
}

impl Tree {
    pub fn new() -> Self {
        let mut t = Self::default();
        t.dirs.insert(String::new(), Dir::default());
        t
    }

    fn ensure(&mut self, dir: &str) {
        if self.dirs.contains_key(dir) {
            return;
        }
        self.dirs.insert(dir.to_string(), Dir::default());
        if let Some(p) = parent_of(dir) {
            self.ensure(p);
            if let Some(parent) = self.dirs.get_mut(p) {
                parent.children.push(dir.to_string());
            }
        }
    }

    /// An audio file in `dir`.
    pub fn add_audio(&mut self, dir: &str) {
        self.ensure(dir);
        if let Some(d) = self.dirs.get_mut(dir) {
            d.audio += 1;
        }
        let mut cur = Some(dir);
        while let Some(c) = cur {
            if let Some(d) = self.dirs.get_mut(c) {
                d.audio_below += 1;
            }
            cur = parent_of(c);
        }
    }

    /// An image in `dir`.
    pub fn add_image(&mut self, dir: &str) {
        self.ensure(dir);
        if let Some(d) = self.dirs.get_mut(dir) {
            d.image = true;
        }
    }

    fn dir(&self, dir: &str) -> &Dir {
        static EMPTY: Dir = Dir {
            audio: 0,
            audio_below: 0,
            image: false,
            children: Vec::new(),
        };
        self.dirs.get(dir).unwrap_or(&EMPTY)
    }

    /// Folders under `dir` that hold audio somewhere.
    fn sounding_children(&self, dir: &str) -> impl Iterator<Item = &String> {
        self.dir(dir)
            .children
            .iter()
            .filter(|c| self.dir(c).audio_below > 0)
    }

    fn has_part_child(&self, dir: &str) -> bool {
        let name = last_part(dir);
        self.sounding_children(dir)
            .any(|c| is_part(last_part(c), name))
    }

    /// A folder that is a pack on its own, judged without its neighbours.
    fn looks_like_pack(&self, dir: &str) -> bool {
        let parent = parent_of(dir).map_or("", last_part);
        let name = last_part(dir);
        !is_part(name, parent)
            && (self.dir(dir).image || self.has_part_child(dir) || has_word(name, PACK_WORDS))
    }

    /// A folder that holds several packs.
    fn is_pile<'a>(&'a self, dir: &'a str, memo: &mut HashMap<&'a str, bool>) -> bool {
        if let Some(&is_pile) = memo.get(dir) {
            return is_pile;
        }
        let is_pile = self.classify_pile(dir, memo);
        memo.insert(dir, is_pile);
        is_pile
    }

    fn classify_pile<'a>(&'a self, dir: &'a str, memo: &mut HashMap<&'a str, bool>) -> bool {
        let name = last_part(dir);
        let kids: Vec<&String> = self
            .sounding_children(dir)
            .filter(|c| !is_part(last_part(c), name))
            .collect();
        let packs = kids.iter().filter(|c| self.looks_like_pack(c)).count();
        if self.dir(dir).image {
            // Its own cover makes it a pack, unless its folders have covers
            // too (a label's folder with its logo, say).
            let covered = kids.iter().filter(|c| self.dir(c).image).count();
            return covered >= 2;
        }
        if packs >= 2 || (has_word(name, PILE_WORDS) && kids.len() >= 2) {
            return true;
        }
        // A folder that leads to packs further down, like Splice's
        // "sounds/packs".
        if self.sounding_children(dir).any(|c| self.is_pile(c, memo)) {
            return true;
        }
        // Several plain folders and nothing else: most likely a shelf of
        // packs. Folders named with a tempo or key are a pack's loops.
        let d = self.dir(dir);
        kids.len() >= 3
            && d.audio == 0
            && !self.has_part_child(dir)
            && kids.iter().all(|c| !tags::has_tempo_or_key(last_part(c)))
    }

    /// The pack folder of every folder that holds audio: folder -> pack
    /// folder. "" as the pack folder means the library folder itself.
    pub fn packs(&self) -> HashMap<String, String> {
        let mut out = HashMap::new();
        // The library folder is one pack when everything in it is sorted
        // into kinds of sounds, or it has a cover of its own.
        let mut memo = HashMap::new();
        let root_is_pack = !self.is_pile("", &mut memo)
            && !self
                .sounding_children("")
                .any(|c| self.is_pile(c, &mut memo))
            && (self.dir("").image
                || (self.has_part_child("")
                    && self
                        .sounding_children("")
                        .all(|c| is_part(last_part(c), ""))));
        if root_is_pack {
            self.assign("", "", &mut out);
        } else {
            self.walk_pile("", &mut out, &mut memo);
        }
        out
    }

    /// Everything under `dir` belongs to `pack`.
    fn assign(&self, dir: &str, pack: &str, out: &mut HashMap<String, String>) {
        if self.dir(dir).audio > 0 {
            out.insert(dir.to_string(), pack.to_string());
        }
        for c in &self.dir(dir).children {
            self.assign(c, pack, out);
        }
    }

    /// `dir` holds packs: decide for each folder in it. Files right in it
    /// make a pack named after it.
    fn walk_pile<'a>(
        &'a self,
        dir: &'a str,
        out: &mut HashMap<String, String>,
        memo: &mut HashMap<&'a str, bool>,
    ) {
        if self.dir(dir).audio > 0 {
            out.insert(dir.to_string(), dir.to_string());
        }
        for c in self.sounding_children(dir) {
            // A "Loops" folder next to packs is a pack of its own, unless
            // it holds packs too.
            if self.is_pile(c, memo) {
                self.walk_pile(c, out, memo);
            } else {
                self.assign(c, c, out);
            }
        }
    }
}

/// The name a pack is shown with: its folder's name, or the library folder's
/// for files that sit right in it.
pub fn pack_name(pack_dir: &str, root_name: &str) -> String {
    if pack_dir.is_empty() {
        root_name.to_string()
    } else {
        last_part(pack_dir).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(audio: &[&str], images: &[&str]) -> Tree {
        let mut t = Tree::new();
        for a in audio {
            t.add_audio(parent_of(a).unwrap_or(""));
        }
        for i in images {
            t.add_image(parent_of(i).unwrap_or(""));
        }
        t
    }

    fn pack_of(t: &Tree, file: &str) -> String {
        t.packs()[parent_of(file).unwrap_or("")].clone()
    }

    #[test]
    fn first_folder_is_a_pack_when_packs_sit_side_by_side() {
        let t = tree(
            &[
                "Trap Essentials/Drums/Kicks/kick 1.wav",
                "Trap Essentials/Loops/Dark 140.wav",
                "Lofi Keys/keys 1.wav",
                "Lofi Keys/keys 2.wav",
            ],
            &[],
        );
        assert_eq!(
            pack_of(&t, "Trap Essentials/Drums/Kicks/kick 1.wav"),
            "Trap Essentials"
        );
        assert_eq!(pack_of(&t, "Lofi Keys/keys 1.wav"), "Lofi Keys");
    }

    #[test]
    fn a_folder_of_packs_is_opened_up() {
        let t = tree(
            &[
                "Drum Kits/Metro Kit/Kicks/k.wav",
                "Drum Kits/Metro Kit/Snares/s.wav",
                "Drum Kits/Wavy Kit/808s/a.wav",
                "Drum Kits/Wavy Kit/Hats/h.wav",
                "Cymatics/Cymatics - Oracle/One Shots/x.wav",
                "Cymatics/Cymatics - Oracle/cover.jpg",
                "Cymatics/Cymatics - Nebula/Loops/y.wav",
                "Cymatics/Cymatics - Nebula/art.png",
            ],
            &[
                "Cymatics/Cymatics - Oracle/cover.jpg",
                "Cymatics/Cymatics - Nebula/art.png",
            ],
        );
        assert_eq!(
            pack_of(&t, "Drum Kits/Metro Kit/Kicks/k.wav"),
            "Drum Kits/Metro Kit"
        );
        assert_eq!(
            pack_of(&t, "Drum Kits/Wavy Kit/Hats/h.wav"),
            "Drum Kits/Wavy Kit"
        );
        assert_eq!(
            pack_of(&t, "Cymatics/Cymatics - Oracle/One Shots/x.wav"),
            "Cymatics/Cymatics - Oracle"
        );
        assert_eq!(
            pack_of(&t, "Cymatics/Cymatics - Nebula/Loops/y.wav"),
            "Cymatics/Cymatics - Nebula"
        );
    }

    #[test]
    fn loop_folders_inside_a_pack_stay_in_it() {
        let t = tree(
            &[
                "Night Drive/Melodies/Dark Vibes 140 Cm/a.wav",
                "Night Drive/Melodies/Lost 120 Am/b.wav",
                "Night Drive/Melodies/Neon 128 F#m/c.wav",
                "Night Drive/Drums/k.wav",
            ],
            &["Night Drive/cover.png"],
        );
        assert_eq!(
            pack_of(&t, "Night Drive/Melodies/Lost 120 Am/b.wav"),
            "Night Drive"
        );
    }

    #[test]
    fn a_library_folder_that_is_one_pack() {
        let t = tree(
            &["Drums/Kicks/k.wav", "Loops/l 140.wav", "One Shots/o.wav"],
            &[],
        );
        assert_eq!(pack_of(&t, "Drums/Kicks/k.wav"), "");
        assert_eq!(pack_name("", "Trap Essentials"), "Trap Essentials");
    }

    #[test]
    fn kinds_of_sounds_next_to_packs() {
        // Loose kicks keep their folder as a pack, and a "Loops" folder full
        // of packs is opened up.
        let t = tree(
            &[
                "Kicks/k1.wav",
                "Kicks/k2.wav",
                "Loops/Afro House Loops Vol 1/Drums/a.wav",
                "Loops/Bossa Kit/b.wav",
                "loose.wav",
            ],
            &[],
        );
        assert_eq!(pack_of(&t, "Kicks/k1.wav"), "Kicks");
        assert_eq!(
            pack_of(&t, "Loops/Afro House Loops Vol 1/Drums/a.wav"),
            "Loops/Afro House Loops Vol 1"
        );
        assert_eq!(pack_of(&t, "Loops/Bossa Kit/b.wav"), "Loops/Bossa Kit");
        assert_eq!(pack_of(&t, "loose.wav"), "");
    }

    #[test]
    fn packs_further_down() {
        let t = tree(
            &[
                "sounds/packs/Lofi Keys by Someone/Keys/k.wav",
                "sounds/packs/Lofi Keys by Someone/Drums/d.wav",
                "sounds/packs/Trap Bells/bell 140.wav",
            ],
            &[],
        );
        assert_eq!(
            pack_of(&t, "sounds/packs/Lofi Keys by Someone/Keys/k.wav"),
            "sounds/packs/Lofi Keys by Someone"
        );
        assert_eq!(
            pack_of(&t, "sounds/packs/Trap Bells/bell 140.wav"),
            "sounds/packs/Trap Bells"
        );
    }

    #[test]
    fn a_shelf_of_plain_folders() {
        let t = tree(
            &[
                "Producer Stuff/Pack Alpha/a.wav",
                "Producer Stuff/Bravo Sounds/b.wav",
                "Producer Stuff/Charlie/c.wav",
            ],
            &[],
        );
        assert_eq!(
            pack_of(&t, "Producer Stuff/Charlie/c.wav"),
            "Producer Stuff/Charlie"
        );
    }
}
