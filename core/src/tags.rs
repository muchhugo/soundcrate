//! Reads what a sample's path already says: instrument, loop or one shot, BPM,
//! key, genre and pack. Most libraries are named well enough that this alone
//! sorts the bulk of the files, before any audio is analyzed.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// Loop or one shot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Loop,
    OneShot,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Loop => "loop",
            Kind::OneShot => "oneshot",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "loop" => Some(Kind::Loop),
            "oneshot" => Some(Kind::OneShot),
            _ => None,
        }
    }
}

/// A musical key: pitch class 0 (C) to 11 (B), and whether it is minor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KeySig {
    pub tonic: u8,
    pub minor: bool,
}

/// What the path says about one sample. Every field is optional because most
/// names only say some of it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NameTags {
    pub instrument: Option<&'static str>,
    pub kind: Option<Kind>,
    pub bpm: Option<f32>,
    pub key: Option<KeySig>,
    pub genre: Option<&'static str>,
    pub pack: Option<String>,
}

/// Instrument ids and the words that mean them, in English, Portuguese and
/// Spanish. Order matters: the first id whose word appears wins, so specific
/// ones (808, open hat) come before general ones (bass, hat).
pub const INSTRUMENTS: &[(&str, &[&str])] = &[
    ("808", &["808", "808s", "sub", "subbass"]),
    (
        "kick",
        &[
            "kick", "kicks", "kck", "kik", "bd", "bassdrum", "bumbo", "bombo",
        ],
    ),
    (
        "snare",
        &["snare", "snares", "snr", "sd", "caixa", "redoblante"],
    ),
    ("clap", &["clap", "claps", "clp", "palma", "palmas"]),
    (
        "hat_open",
        &[
            "ohh",
            "ohat",
            "openhat",
            "openhh",
            "openhihat",
            "hat open",
            "hh open",
            "hihat open",
            "hat aberto",
            "chimbal aberto",
        ],
    ),
    (
        "hat_closed",
        &[
            "chh",
            "chat",
            "closedhat",
            "closedhh",
            "closedhihat",
            "hat closed",
            "hh closed",
            "hihat closed",
            "hat fechado",
            "chimbal fechado",
        ],
    ),
    (
        "hat",
        &[
            "hat", "hats", "hh", "hihat", "hihats", "chimbal", "chimbau", "charles",
        ],
    ),
    (
        "cymbal",
        &[
            "crash", "ride", "cymbal", "cymbals", "cym", "prato", "platillo", "splash", "china",
        ],
    ),
    ("tom", &["tom", "toms", "tambor"]),
    ("rim", &["rim", "rims", "rimshot", "sidestick", "aro"]),
    (
        "shaker",
        &[
            "shaker",
            "shakers",
            "shk",
            "tamb",
            "tambourine",
            "pandeiro",
            "chocalho",
            "ganza",
        ],
    ),
    (
        "perc",
        &[
            "perc",
            "percs",
            "percussion",
            "percussao",
            "percusion",
            "conga",
            "congas",
            "bongo",
            "bongos",
            "cowbell",
            "woodblock",
            "timbale",
            "timbales",
            "atabaque",
            "agogo",
            "surdo",
            "cuica",
            "repique",
        ],
    ),
    (
        "bass",
        &[
            "bass",
            "basses",
            "bassline",
            "basslines",
            "baixo",
            "bajo",
            "reese",
        ],
    ),
    (
        "keys",
        &[
            "keys", "key", "piano", "pianos", "rhodes", "epiano", "organ", "orgao", "teclado",
            "wurli",
        ],
    ),
    ("pad", &["pad", "pads"]),
    ("lead", &["lead", "leads"]),
    ("pluck", &["pluck", "plucks"]),
    ("arp", &["arp", "arps", "arpeggio"]),
    (
        "guitar",
        &[
            "guitar",
            "guitars",
            "gtr",
            "guitarra",
            "violao",
            "guitarras",
        ],
    ),
    (
        "strings",
        &[
            "strings", "string", "violin", "viola", "cello", "cordas", "cuerdas",
        ],
    ),
    (
        "brass",
        &[
            "brass",
            "horn",
            "horns",
            "trumpet",
            "trombone",
            "sax",
            "saxophone",
            "metais",
        ],
    ),
    (
        "vocal",
        &[
            "vox",
            "vocal",
            "vocals",
            "voice",
            "voz",
            "acapella",
            "acapellas",
            "chant",
            "chants",
            "adlib",
            "adlibs",
            "vocoder",
        ],
    ),
    (
        "riser",
        &[
            "riser", "risers", "uplifter", "sweep", "sweeps", "rise", "buildup",
        ],
    ),
    (
        "impact",
        &[
            "impact",
            "impacts",
            "boom",
            "downlifter",
            "sub drop",
            "subdrop",
        ],
    ),
    (
        "fx",
        &[
            "fx", "sfx", "effect", "effects", "efeito", "efeitos", "noise", "texture", "textures",
            "foley",
        ],
    ),
    ("synth", &["synth", "synths", "sintetizador", "sinte"]),
    (
        "melody",
        &[
            "melody", "melodies", "melodia", "melodias", "chord", "chords", "acordes", "acorde",
        ],
    ),
    (
        "drums",
        &[
            "drums",
            "drum",
            "beat",
            "beats",
            "groove",
            "grooves",
            "top",
            "tops",
            "bateria",
            "breakbeat",
            "break",
            "breaks",
            "fill",
            "fills",
        ],
    ),
];

/// Genre ids and the words or word pairs that mean them.
/// Instrument ids that have no pitch worth measuring.
pub const DRUMS: &[&str] = &[
    "kick",
    "snare",
    "clap",
    "hat_open",
    "hat_closed",
    "hat",
    "cymbal",
    "tom",
    "rim",
    "shaker",
    "perc",
    "drums",
];

/// True for drum sounds, whose measured key is noise.
pub fn is_drum(instrument: &str) -> bool {
    DRUMS.contains(&instrument)
}

pub const GENRES: &[(&str, &[&str])] = &[
    (
        "funk_br",
        &[
            "funk br",
            "funkbr",
            "brazilian funk",
            "funk brasileiro",
            "baile funk",
            "mandelao",
            "bh funk",
            "funk mtg",
            "mtg",
        ],
    ),
    ("trap", &["trap"]),
    ("drill", &["drill"]),
    ("phonk", &["phonk"]),
    ("dnb", &["dnb", "drum and bass", "drumnbass", "jungle"]),
    ("dubstep", &["dubstep", "riddim"]),
    ("future_bass", &["future bass"]),
    ("house", &["house", "deep house", "tech house"]),
    ("techno", &["techno"]),
    ("trance", &["trance", "psytrance"]),
    ("lofi", &["lofi", "lo fi"]),
    ("boom_bap", &["boom bap", "boombap"]),
    ("hip_hop", &["hip hop", "hiphop", "rap"]),
    ("rnb", &["rnb", "r&b", "randb"]),
    ("reggaeton", &["reggaeton", "dembow", "perreo"]),
    ("afrobeats", &["afrobeat", "afrobeats", "afro"]),
    ("amapiano", &["amapiano"]),
    ("jersey_club", &["jersey club", "jersey"]),
    ("garage", &["garage", "ukg"]),
    ("pop", &["pop"]),
    ("edm", &["edm", "big room", "bigroom"]),
    (
        "brega",
        &["brega", "bregafunk", "piseiro", "pisadinha", "arrocha"],
    ),
    ("pagode", &["pagode", "samba"]),
    ("sertanejo", &["sertanejo"]),
    ("rock", &["rock"]),
    ("jazz", &["jazz", "jazzy"]),
    ("soul", &["soul", "funk soul"]),
    ("ambient", &["ambient", "cinematic"]),
];

const LOOP_WORDS: &[&str] = &["loop", "loops", "lp"];
const ONE_SHOT_WORDS: &[&str] = &[
    "oneshot",
    "oneshots",
    "one shot",
    "one shots",
    "os",
    "shot",
    "shots",
    "hit",
    "hits",
    "fill",
    "fills",
    "roll",
    "rolls",
    "stab",
    "stabs",
    "riser",
    "risers",
    "impact",
    "impacts",
    "downlifter",
    "uplifter",
    "sweep",
    "sweeps",
    "crash",
];

/// Reads `path`, which should be relative to the folder the user added
/// (`root_name` is that folder's own name). The file name counts more than the
/// folders above it.
pub fn from_path(rel_path: &Path, root_name: &str) -> NameTags {
    let components: Vec<String> = rel_path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    let Some((file, folders)) = components.split_last() else {
        return NameTags::default();
    };
    let stem = Path::new(file)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();

    let file_words = words(&stem);
    // Nearest folder first.
    let folder_words: Vec<Vec<String>> = folders.iter().rev().map(|f| words(f)).collect();

    let mut tags = NameTags {
        pack: Some(
            folders
                .first()
                .cloned()
                .unwrap_or_else(|| root_name.to_string()),
        ),
        ..NameTags::default()
    };

    tags.instrument = find(INSTRUMENTS, &file_words)
        .or_else(|| folder_words.iter().find_map(|w| find(INSTRUMENTS, w)));
    tags.kind = kind(&file_words).or_else(|| folder_words.iter().find_map(|w| kind(w)));
    let all_folder_words: Vec<String> = folder_words.iter().flatten().cloned().collect();
    tags.genre = find(GENRES, &file_words)
        .or_else(|| find(GENRES, &all_folder_words))
        .or_else(|| find(GENRES, &words(root_name)));
    tags.bpm = bpm(&file_words, tags.kind != Some(Kind::OneShot));
    tags.key = key(&stem);
    // A tempo in the name doesn't make a loop: packs put the tempo on
    // melodic one shots, fills and stabs too. The audio decides those.
    tags
}

/// True when a folder or file name carries a tempo or a key, as loop folders
/// often do ("Dark Vibes 140 Cm").
pub fn has_tempo_or_key(name: &str) -> bool {
    bpm(&words(name), true).is_some() || key(name).is_some()
}

/// Splits a name into lowercase words at separators, camelCase and
/// letter/digit boundaries: "DarkKick_808-02" -> dark, kick, 808, 02.
pub fn words(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut prev: Option<char> = None;
    for c in name.chars() {
        // macOS often stores "ç" as "c" followed by a combining cedilla.
        // The mark belongs to the letter before it: drop it, as the accent
        // folding below does for a composed letter, instead of splitting
        // the word there.
        if ('\u{0300}'..='\u{036F}').contains(&c) {
            continue;
        }
        if !c.is_alphanumeric() && c != '&' {
            flush(&mut cur, &mut out);
            prev = None;
            continue;
        }
        if let Some(p) = prev {
            let camel = p.is_lowercase() && c.is_uppercase();
            let digit_edge = p.is_ascii_digit() != c.is_ascii_digit();
            if camel || digit_edge {
                flush(&mut cur, &mut out);
            }
        }
        cur.extend(fold_accents(c).to_lowercase());
        prev = Some(c);
    }
    flush(&mut cur, &mut out);
    out
}

fn flush(cur: &mut String, out: &mut Vec<String>) {
    if !cur.is_empty() {
        out.push(std::mem::take(cur));
    }
}

fn fold_accents(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
        'ç' | 'Ç' => 'c',
        'ñ' | 'Ñ' => 'n',
        other => other,
    }
}

/// True when `phrase` (one or more words) appears in `words`, either as
/// consecutive words or glued together ("hi hat" matches "hihat" and the reverse).
fn contains_phrase(words: &[String], phrase: &str) -> bool {
    let parts: Vec<&str> = phrase.split(' ').collect();
    let glued: String = parts.concat();
    if words.contains(&glued) {
        return true;
    }
    if parts.len() > 1 {
        return words
            .windows(parts.len())
            .any(|win| win.iter().zip(&parts).all(|(w, p)| w == p));
    }
    // A single word also matches two consecutive words glued ("hi" "hat").
    words
        .windows(2)
        .any(|win| format!("{}{}", win[0], win[1]) == glued)
}

fn find(table: &[(&'static str, &[&str])], words: &[String]) -> Option<&'static str> {
    if words.is_empty() {
        return None;
    }
    table
        .iter()
        .find(|(_, syn)| syn.iter().any(|s| contains_phrase(words, s)))
        .map(|(id, _)| *id)
}

fn kind(words: &[String]) -> Option<Kind> {
    if LOOP_WORDS.iter().any(|w| contains_phrase(words, w)) {
        Some(Kind::Loop)
    } else if ONE_SHOT_WORDS.iter().any(|w| contains_phrase(words, w)) {
        Some(Kind::OneShot)
    } else {
        None
    }
}

/// "140bpm", "bpm 140", or a lone number from 60 to 200 when the sound may be
/// a loop. 808 is a drum machine, never a tempo.
fn bpm(words: &[String], may_be_loop: bool) -> Option<f32> {
    let num = |w: &String| -> Option<f32> {
        if !w.chars().all(|c| c.is_ascii_digit()) || w.len() > 3 {
            return None;
        }
        let n: f32 = w.parse().ok()?;
        (50.0..=250.0).contains(&n).then_some(n)
    };
    for (i, w) in words.iter().enumerate() {
        if w == "bpm" {
            if let Some(n) = i.checked_sub(1).and_then(|j| num(&words[j])) {
                return Some(n);
            }
            if let Some(n) = words.get(i + 1).and_then(num) {
                return Some(n);
            }
        }
    }
    if !may_be_loop {
        return None;
    }
    // A number followed by a unit is a sample rate, bit depth or size
    // ("96k", "24bit"), never a tempo.
    const UNITS: &[&str] = &[
        "k", "khz", "hz", "bit", "bits", "kbps", "ms", "s", "sec", "mb",
    ];
    let lone: Vec<f32> = words
        .iter()
        .enumerate()
        .filter(|(i, _)| {
            !words
                .get(i + 1)
                .is_some_and(|n| UNITS.contains(&n.as_str()))
        })
        .map(|(_, w)| w)
        .filter(|w| w.as_str() != "808" && w.as_str() != "909" && w.as_str() != "707")
        .filter_map(num)
        .filter(|n| (60.0..=200.0).contains(n))
        .collect();
    (lone.len() == 1).then(|| lone[0])
}

/// Finds a key in the original name: "Am", "A min", "C#maj", "F#m", "Ebm",
/// "in F", "Key of D". A bare letter only counts after "in" or "key", because
/// "Snare A" is usually a variation, not a key.
fn key(stem: &str) -> Option<KeySig> {
    let segs: Vec<&str> = stem
        .split(|c: char| !c.is_alphanumeric() && c != '#' && c != '♯' && c != '♭')
        .filter(|s| !s.is_empty())
        .collect();
    for (i, seg) in segs.iter().enumerate() {
        let after_key_word = i > 0
            && matches!(
                segs[i - 1].to_lowercase().as_str(),
                "in" | "key" | "of" | "tom"
            );
        if let Some(k) = parse_key(seg, segs.get(i + 1).copied(), after_key_word) {
            return Some(k);
        }
    }
    None
}

fn parse_key(seg: &str, next: Option<&str>, after_key_word: bool) -> Option<KeySig> {
    let mut chars = seg.chars().peekable();
    let letter = chars.next()?;
    if !letter.is_ascii_uppercase() {
        return None;
    }
    let base: i32 = match letter {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest: String = chars.collect();
    let (shift, quality) = if let Some(r) = rest.strip_prefix('#').or(rest.strip_prefix('♯')) {
        (1, r.to_string())
    } else if let Some(r) = rest.strip_prefix('♭') {
        (-1, r.to_string())
    } else if rest.starts_with('b') && !rest.starts_with("bpm") {
        (-1, rest[1..].to_string())
    } else if let Some(r) = rest.strip_prefix("sharp") {
        (1, r.to_string())
    } else if let Some(r) = rest.strip_prefix("flat") {
        (-1, r.to_string())
    } else {
        (0, rest)
    };
    let quality_of = |q: &str| -> Option<bool> {
        match q {
            "m" | "min" | "minor" | "Min" | "Minor" | "MIN" | "moll" | "menor" => Some(true),
            "M" | "maj" | "major" | "Maj" | "Major" | "MAJ" | "maior" => Some(false),
            _ => None,
        }
    };
    let minor = if quality.is_empty() {
        match next.and_then(quality_of) {
            Some(m) => m,
            None if after_key_word || shift != 0 => false,
            None => return None,
        }
    } else {
        quality_of(&quality)?
    };
    Some(KeySig {
        tonic: (base + shift).rem_euclid(12) as u8,
        minor,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(p: &str) -> NameTags {
        from_path(Path::new(p), "Samples")
    }

    #[test]
    fn splits_words() {
        assert_eq!(words("DarkKick_808-02"), ["dark", "kick", "808", "02"]);
        assert_eq!(words("Caixa Funk Média"), ["caixa", "funk", "media"]);
        assert_eq!(words("140BPM"), ["140", "bpm"]);
    }

    #[test]
    fn instruments_from_name_and_folder() {
        assert_eq!(tags("Kicks/Hard 01.wav").instrument, Some("kick"));
        assert_eq!(tags("Pack/BD_hard.wav").instrument, Some("kick"));
        assert_eq!(tags("Pack/Open Hat 2.wav").instrument, Some("hat_open"));
        assert_eq!(tags("Pack/OHH_03.wav").instrument, Some("hat_open"));
        assert_eq!(tags("Pack/hi hat 3.wav").instrument, Some("hat"));
        assert_eq!(tags("Pack/hat_closed.wav").instrument, Some("hat_closed"));
        assert_eq!(
            tags("Pack/Chimbal Aberto 1.wav").instrument,
            Some("hat_open")
        );
        assert_eq!(tags("Pack/808 Mafia Glide C.wav").instrument, Some("808"));
        assert_eq!(tags("Pack/Bass/deep one.wav").instrument, Some("bass"));
        assert_eq!(
            tags("Funk BR Vol 2/Caixas/caixa seca.wav").instrument,
            Some("snare")
        );
        assert_eq!(tags("Pack/random_thing.wav").instrument, None);
    }

    #[test]
    fn kind_bpm_and_key() {
        let t = tags("Trap Essentials/Loops/Dark_Melody_140bpm_Am.wav");
        assert_eq!(t.kind, Some(Kind::Loop));
        assert_eq!(t.bpm, Some(140.0));
        assert_eq!(
            t.key,
            Some(KeySig {
                tonic: 9,
                minor: true
            })
        );
        assert_eq!(t.instrument, Some("melody"));
        assert_eq!(t.genre, Some("trap"));
        assert_eq!(t.pack.as_deref(), Some("Trap Essentials"));

        let t = tags("Pack/Keys Loop 92 C#maj.wav");
        assert_eq!(t.bpm, Some(92.0));
        assert_eq!(
            t.key,
            Some(KeySig {
                tonic: 1,
                minor: false
            })
        );

        let t = tags("Pack/Pad - F# min.wav");
        assert_eq!(
            t.key,
            Some(KeySig {
                tonic: 6,
                minor: true
            })
        );
        assert_eq!(
            tags("Pack/Bass in F.wav").key,
            Some(KeySig {
                tonic: 5,
                minor: false
            })
        );
        assert_eq!(
            tags("Pack/Lead Ebm 128 BPM.wav").key,
            Some(KeySig {
                tonic: 3,
                minor: true
            })
        );
        assert_eq!(tags("Pack/Lead Ebm 128 BPM.wav").bpm, Some(128.0));
        // A variation letter isn't a key, and 808 isn't a tempo.
        assert_eq!(tags("Pack/Snare A.wav").key, None);
        assert_eq!(tags("Pack/808 long.wav").bpm, None);
        assert_eq!(tags("Pack/One Shots/Kick 120.wav").bpm, None);
        // Sample rates and bit depths are not tempos.
        let t = tags("Pack/snare_low_96k.wav");
        assert_eq!(t.bpm, None);
        assert_ne!(t.kind, Some(Kind::Loop));
        assert_eq!(tags("Pack/Pad 24bit.wav").bpm, None);
        assert_eq!(
            tags("Pack/One Shots/Kick 120.wav").kind,
            Some(Kind::OneShot)
        );
    }

    #[test]
    fn a_tempo_alone_doesnt_make_a_loop() {
        // Melodic one shots often carry the pack's tempo and key.
        let t = tags("Night Drive/Melodies/Dark Pluck 140 Cm.wav");
        assert_eq!(t.bpm, Some(140.0));
        assert_eq!(t.kind, None);
        // Fills and stabs are one shots even with a tempo.
        assert_eq!(
            tags("Pack/Drums/Drum Fill 03 140.wav").kind,
            Some(Kind::OneShot)
        );
        assert_eq!(tags("Pack/Snare Roll 128bpm.wav").kind, Some(Kind::OneShot));
        assert_eq!(tags("Pack/Brass Stab C.wav").kind, Some(Kind::OneShot));
        // A loop folder still says loop.
        assert_eq!(tags("Pack/Loops/Dark 140.wav").kind, Some(Kind::Loop));
        assert!(has_tempo_or_key("Dark Vibes 140 Cm"));
        assert!(!has_tempo_or_key("Metro Boomin Kit"));
    }

    #[test]
    fn genre_and_pack() {
        assert_eq!(tags("Funk BR Vol 2/kick.wav").genre, Some("funk_br"));
        assert_eq!(tags("Lo-Fi Dreams/keys.wav").genre, Some("lofi"));
        assert_eq!(tags("kick.wav").pack.as_deref(), Some("Samples"));
    }

    #[test]
    fn mac_style_accents_keep_words_whole() {
        // "Caçapa" and "Órgão Pad" as macOS file names often spell them.
        assert_eq!(words("Cac\u{327}apa"), words("Caçapa"));
        assert_eq!(words("Cac\u{327}apa"), ["cacapa"]);
        assert_eq!(words("O\u{301}rga\u{303}o Pad"), words("Órgão Pad"));
        assert_eq!(words("O\u{301}rga\u{303}o Pad"), ["orgao", "pad"]);
    }
}
