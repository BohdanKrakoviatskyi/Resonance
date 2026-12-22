//! Counted texts and sizes of the library pages and dialogs.

use gpui::SharedString;

use crate::i18n::{locale, t};

/// The CLDR plural category of a whole number.
fn category(locale: &str, n: usize) -> &'static str {
    let (ten, hundred) = (n % 10, n % 100);
    let few = (2..=4).contains(&ten) && !(12..=14).contains(&hundred);
    match locale {
        "ru" | "uk" if ten == 1 && hundred != 11 => "one",
        "ru" | "uk" if few => "few",
        "ru" | "uk" => "many",
        "pl" if n == 1 => "one",
        "pl" if few => "few",
        "pl" => "many",
        "fr" | "pt" if n <= 1 => "one",
        "id" => "other",
        _ if n == 1 => "one",
        _ => "other",
    }
}

/// `t(key, { count })`: `key_<category>`, then `key_plural`, then `key`.
pub(crate) fn counted(key: &str, count: usize) -> SharedString {
    let text = [
        format!("{key}_{}", category(locale(), count)),
        format!("{key}_plural"),
    ]
    .iter()
    .find_map(|candidate| {
        let value = t(candidate);
        (value.as_ref() != candidate).then_some(value)
    })
    .unwrap_or_else(|| t(key));
    text.replace("{count}", &count.to_string()).into()
}

/// `formatStorageBytes`.
pub(crate) fn storage_bytes(bytes: u64) -> String {
    let kb = bytes as f64 / 1024.;
    let mb = kb / 1024.;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if kb < 1024. {
        format!("{kb:.1} KB")
    } else if mb < 1024. {
        format!("{mb:.1} MB")
    } else {
        format!("{:.2} GB", mb / 1024.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plural_categories_and_sizes() {
        assert_eq!(category("ru", 21), "one");
        assert_eq!(category("ru", 3), "few");
        assert_eq!(category("ru", 11), "many");
        assert_eq!(category("en", 0), "other");
        assert_eq!(storage_bytes(0), "0 B");
        assert_eq!(storage_bytes(1536), "1.5 KB");
        assert_eq!(storage_bytes(3 << 30), "3.00 GB");
    }
}
