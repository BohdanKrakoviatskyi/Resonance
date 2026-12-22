//! Which search hits answer the query (`ranking.ts`).

const STOP_WORDS: &[&str] = &[
    "the",
    "a",
    "an",
    "of",
    "in",
    "on",
    "to",
    "and",
    "or",
    "feat",
    "ft",
    "official",
    "audio",
    "video",
    "music",
    "lyrics",
    "и",
    "в",
    "на",
    "с",
    "со",
    "к",
    "по",
    "о",
    "об",
    "из",
    "клип",
    "трек",
    "песня",
];

const JUNK_PHRASES: &[&str] = &[
    "reaction",
    "reacts",
    "reacting",
    "first time hearing",
    "first time listening",
    "first time reacting",
    "tutorial",
    "how to play",
    "guitar lesson",
    "bass lesson",
    "drum lesson",
    "piano tutorial",
    "sheet music",
    "synthesia",
    "guitar tab",
    "bass tab",
    "drum tab",
    "drum cover",
    "guitar cover",
    "bass cover",
    "fingerstyle",
    "choreography",
    "dance cover",
    "dance practice",
    "dance video",
    "unboxing",
    "review",
    "podcast",
    "interview",
    "full episode",
    "1 hour loop",
    "10 hours",
    "1 hour version",
    "top 10",
    "top 20",
    "top 50",
    "all songs compilation",
    "playlist",
    "full album",
    "album stream",
    "greatest hits",
    "discography",
    "реакция",
    "реакции",
    "реакцию",
    "реагирует",
    "разбор",
    "как играть",
    "ноты",
    "обучение",
    "гитарный кавер",
    "бас кавер",
    "барабанный кавер",
    "интервью",
    "подкаст",
    "обзор",
    "плейлист",
    "полный альбом",
    "дискография",
    "все песни",
];

const MOD_WORDS: &[&str] = &[
    "nightcore",
    "slowed",
    "reverb",
    "sped up",
    "speed up",
    "bass boosted",
    "8d audio",
    "замедленная",
    "замедленный",
    "реверб",
];

const PUNCTUATION: &str = "()[]-–—_\"'!?.,:;/\\|#";

pub fn normalize_search_text(value: &str) -> String {
    let replaced: String = value
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'ё' => 'е',
            '!' => 'i',
            '$' => 's',
            c if PUNCTUATION.contains(c) => ' ',
            c => c,
        })
        .collect();
    replaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn query_tokens(query: &str) -> Vec<String> {
    normalize_search_text(query)
        .split(' ')
        .filter(|word| !word.is_empty() && !STOP_WORDS.contains(word))
        .map(str::to_owned)
        .collect()
}

/// A reaction, lesson or slowed upload the query did not ask for.
pub fn is_junk_video(title: &str, query: &str) -> bool {
    let title = normalize_search_text(title);
    let query = normalize_search_text(query);
    if JUNK_PHRASES
        .iter()
        .any(|phrase| title.contains(phrase) && !query.contains(phrase))
    {
        return true;
    }
    let wants_mod = MOD_WORDS.iter().any(|word| query.contains(word));
    !wants_mod && MOD_WORDS.iter().any(|word| title.contains(word))
}

pub fn matches_query_well(query: &str, title: &str, artist_names: &[&str]) -> bool {
    let tokens = query_tokens(query);
    if tokens.is_empty() {
        return true;
    }
    let combined = normalize_search_text(&format!("{title} {}", artist_names.join(" ")));
    let matched = tokens
        .iter()
        .filter(|token| combined.contains(token.as_str()))
        .count();
    let threshold = if tokens.len() <= 2 {
        tokens.len()
    } else {
        (tokens.len() * 3).div_ceil(4)
    };
    matched >= threshold
}
