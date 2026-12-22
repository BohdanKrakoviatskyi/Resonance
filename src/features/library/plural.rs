//! `translator.ts`: the plural form of a counted text.

use gpui::SharedString;

use crate::i18n::{locale, t};

fn category(locale: &str, n: u64) -> &'static str {
    let (ten, hundred) = (n % 10, n % 100);
    let few = (2..=4).contains(&ten) && !(12..=14).contains(&hundred);
    match locale {
        "ru" | "uk" if ten == 1 && hundred != 11 => "one",
        "ru" | "uk" if few => "few",
        "ru" | "uk" => "many",
        "pl" if n == 1 => "one",
        "pl" if few => "few",
        "pl" => "many",
        "id" => "other",
        "fr" | "pt" if n < 2 => "one",
        _ if n == 1 => "one",
        _ => "other",
    }
}

/// `t(key, { count })`: `key_<category>`, else `key_plural`, else `key`.
pub(super) fn count_text(key: &str, count: usize) -> SharedString {
    let found = [
        format!("{key}_{}", category(locale(), count as u64)),
        format!("{key}_plural"),
    ]
    .into_iter()
    .find_map(|candidate| {
        let text = t(&candidate);
        (text.as_ref() != candidate).then_some(text)
    })
    .unwrap_or_else(|| t(key));
    text_with_count(&found, count).into()
}

fn text_with_count(template: &str, count: usize) -> String {
    template.replace("{count}", &count.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_and_filling() {
        assert_eq!(category("ru", 21), "one");
        assert_eq!(category("uk", 3), "few");
        assert_eq!(category("ru", 12), "many");
        assert_eq!(category("en", 0), "other");
        assert_eq!(count_text("common.songs", 1).as_ref(), "1 song");
        assert_eq!(count_text("common.songs", 7).as_ref(), "7 songs");
    }
}
