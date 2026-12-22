//! What the script of a title says about the language sung.

/// An ISO code, or `auto` when the letters do not tell.
pub fn guess(text: &str) -> &'static str {
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphabetic()).collect();
    let cyrillic = letters
        .iter()
        .filter(|c| matches!(c, '\u{0400}'..='\u{052F}'))
        .count();
    if cyrillic * 2 <= letters.len() {
        return "auto";
    }
    let ukrainian = text
        .to_lowercase()
        .contains(|c| matches!(c, 'і' | 'ї' | 'є' | 'ґ'));
    if ukrainian { "uk" } else { "ru" }
}

#[cfg(test)]
mod tests {
    use super::guess;

    #[test]
    fn the_script_tells_cyrillic_languages() {
        assert_eq!(guess("Группа крови Кино"), "ru");
        assert_eq!(guess("Обійми Океан Ельзи"), "uk");
        assert_eq!(guess("One More Time Daft Punk"), "auto");
        assert_eq!(guess("123"), "auto");
    }
}
