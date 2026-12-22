//! Whether two credits name one artist (`shared/media/matching/artists.ts`).

use super::phonetic::{normalize_track_string, to_phonetic_latin};

const KNOWN_ARTIST_ALIASES: &[&[&str]] = &[
    &["в цой", "виктор цой", "цой", "кино"],
    &[
        "горшок",
        "михаил горшенев",
        "князь",
        "андрей князев",
        "киш",
        "король и шут",
    ],
    &["лсп", "lsp"],
    &["пошлая молли", "poshlaya molly"],
    &["xxxmanera", "хххманера"],
    &["og buda", "ог буда"],
    &["scally milano", "скалли милано"],
    &["uglystephan", "аглистефан"],
    &["три дня дождя", "three days of rain"],
    &[
        "miyagi",
        "мияги",
        "эндшпиль",
        "endspiel",
        "andy panda",
        "энди панда",
        "hajime",
    ],
    &["скриптонит", "scriptonite", "gruppa skryptonite"],
    &["pharaoh", "фараон"],
    &["boulevard depo", "бульвар депо"],
    &["saluki", "салуки"],
    &["markul", "маркул"],
    &["oxxxymiron", "оксимирон"],
    &["noize mc", "нойз мс"],
    &["валентин стрыкало", "юрий каплан", "стрыкало"],
    &["serebro", "серебро"],
    &["tatu", "t a t u", "тату"],
    &["macan", "макан"],
    &["kizaru", "кизару"],
    &["big baby tape", "биг бейби тейп", "bbtape"],
    &["егор крид", "egor kreed"],
    &["morgenshtern", "моргенштерн"],
    &["mc doni", "doni", "дони"],
    &["не будите спящих", "ne budite spyashchikh"],
    &["дискотека авария", "diskoteka avariya"],
];

fn contains_either(left: &str, right: &str, min_length: usize) -> bool {
    left.chars().count() >= min_length
        && right.chars().count() >= min_length
        && (left.contains(right) || right.contains(left))
}

pub fn artists_match(source: &str, candidate: &str) -> bool {
    if source.is_empty() || candidate.is_empty() {
        return false;
    }
    let source_clean = normalize_track_string(source);
    let candidate_clean = normalize_track_string(candidate);
    if !source_clean.is_empty() && source_clean == candidate_clean {
        return true;
    }
    let source_compact = source_clean.replace(' ', "");
    let candidate_compact = candidate_clean.replace(' ', "");
    if !source_compact.is_empty() && source_compact == candidate_compact {
        return true;
    }
    if KNOWN_ARTIST_ALIASES.iter().any(|aliases| {
        aliases.contains(&source_clean.as_str()) && aliases.contains(&candidate_clean.as_str())
    }) {
        return true;
    }
    if contains_either(&source_compact, &candidate_compact, 3) {
        return true;
    }
    let source_phonetic = to_phonetic_latin(source);
    let candidate_phonetic = to_phonetic_latin(candidate);
    if !source_phonetic.is_empty() && source_phonetic == candidate_phonetic {
        return true;
    }
    contains_either(&source_phonetic, &candidate_phonetic, 4)
}
