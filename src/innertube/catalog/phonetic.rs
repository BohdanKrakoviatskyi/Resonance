//! Latin spelling and normal form of names (`shared/media/matching/phonetic.ts`).

use std::sync::LazyLock;

use regex::Regex;

use crate::innertube::mappers::pattern;

static EXTENSION: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"(?i)\.(?:mp3|wav|flac|m4a|aac|ogg)(?-u:\b)"));
static TRAILING_E: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"e(?-u:\b)"));
static NOT_WORD: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"[^\p{L}\p{N}]+"));
static NOT_LATIN: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"[^a-z0-9\s]"));

fn latin(c: char) -> Option<&'static str> {
    Some(match c {
        'а' => "a",
        'б' => "b",
        'в' => "v",
        'г' | 'ґ' => "g",
        'д' => "d",
        'е' | 'ё' | 'э' => "e",
        'ж' => "zh",
        'з' => "z",
        'и' | 'і' => "i",
        'й' | 'ы' => "y",
        'к' => "k",
        'л' => "l",
        'м' => "m",
        'н' => "n",
        'о' => "o",
        'п' => "p",
        'р' => "r",
        'с' => "s",
        'т' => "t",
        'у' => "u",
        'ф' => "f",
        'х' => "h",
        'ц' => "ts",
        'ч' => "ch",
        'ш' => "sh",
        'щ' => "shch",
        'ъ' | 'ь' => "",
        'ю' => "yu",
        'я' => "ya",
        'є' => "ye",
        'ї' => "yi",
        _ => return None,
    })
}

fn replace(pattern: &Option<Regex>, text: String, with: &str) -> String {
    match pattern {
        Some(pattern) => pattern.replace_all(&text, with).into_owned(),
        None => text,
    }
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn to_phonetic_latin(value: &str) -> String {
    let mut result = String::with_capacity(value.len());
    for c in value.to_lowercase().chars() {
        match latin(c) {
            Some(spelled) => result.push_str(spelled),
            None => result.push(c),
        }
    }
    let result = result
        .replace("kh", "h")
        .replace(['y', 'j'], "i")
        .replace('w', "v")
        .replace("ph", "f")
        .replace("oo", "u")
        .replace("ee", "i")
        .replace('z', "s");
    let result = replace(&TRAILING_E, result, "");
    collapse(&replace(&NOT_LATIN, result, " "))
}

pub fn normalize_words(value: &str) -> String {
    collapse(&replace(&NOT_WORD, value.to_lowercase(), " "))
}

pub fn normalize_track_string(value: &str) -> String {
    let value = value.replace(['ё', 'Ё'], "е");
    normalize_words(&replace(&EXTENSION, value, ""))
}
