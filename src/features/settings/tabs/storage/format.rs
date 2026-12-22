//! Byte counts, song estimates, plurals and the counting tween.

use std::time::{Duration, Instant};

use gpui::{App, ElementId, SharedString, Window};

use crate::{i18n, util::ease::out_quint_ui};

pub const GB: u64 = 1024 * 1024 * 1024;
const TWEEN: Duration = Duration::from_millis(700);

/// `formatStorageBytes`.
pub fn bytes(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let kb = bytes as f64 / 1024.;
    if kb < 1024. {
        return format!("{kb:.1} KB");
    }
    let mb = kb / 1024.;
    if mb < 1024. {
        return format!("{mb:.1} MB");
    }
    format!("{:.2} GB", mb / 1024.)
}

/// Free space, in whole gigabytes once there is that much.
pub fn free(free: u64) -> String {
    if free >= GB {
        format!("{} GB", (free as f64 / GB as f64).round())
    } else {
        bytes(free)
    }
}

/// A rounded count of the songs that fit in `limit`.
pub fn estimate_songs(limit: u64, song: u64) -> u64 {
    let count = limit as f64 / song.max(1) as f64;
    let step = if count >= 1000. {
        100.
    } else if count >= 100. {
        10.
    } else {
        1.
    };
    ((count / step).round() * step).max(1.) as u64
}

/// The CLDR category of a whole number in the app's languages.
fn category(locale: &str, count: u64) -> &'static str {
    let (tens, hundreds) = (count % 10, count % 100);
    match locale {
        "ru" | "uk" if tens == 1 && hundreds != 11 => "one",
        "ru" | "uk" | "pl" if (2..=4).contains(&tens) && !(12..=14).contains(&hundreds) => "few",
        "pl" if count == 1 => "one",
        "ru" | "uk" | "pl" => "many",
        "id" | "tr" if count != 1 => "other",
        "fr" | "pt" if count < 2 => "one",
        _ if count == 1 => "one",
        _ => "other",
    }
}

/// `t("common.songs", { count })`.
pub fn songs(count: u64) -> SharedString {
    let key = format!("common.songs_{}", category(i18n::locale(), count));
    let mut text = i18n::t(&key);
    if text.as_ref() == key {
        text = i18n::t("common.songs_plural");
    }
    text.replace("{count}", &count.to_string()).into()
}

#[derive(Clone, Copy)]
struct Tween {
    from: f64,
    to: f64,
    started: Instant,
}

impl Tween {
    fn at(&self, now: Instant) -> f64 {
        let t = (now.duration_since(self.started).as_secs_f32() / TWEEN.as_secs_f32()).min(1.);
        self.from + (self.to - self.from) * f64::from(out_quint_ui()(t))
    }
}

/// Follows `value` with a 0.7s ease, for numbers that count up and down (`useTweenedNumber`).
pub fn tweened(id: impl Into<ElementId>, value: u64, window: &mut Window, cx: &mut App) -> u64 {
    let target = value as f64;
    let state = window.use_keyed_state(id.into(), cx, |_, _| Tween {
        from: target,
        to: target,
        started: Instant::now(),
    });
    let now = Instant::now();
    let tween = state.update(cx, |tween, _| {
        if tween.to != target {
            *tween = Tween {
                from: tween.at(now),
                to: target,
                started: now,
            };
        }
        *tween
    });
    if tween.from != tween.to && now.duration_since(tween.started) < TWEEN {
        window.request_animation_frame();
        return tween.at(now).round() as u64;
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_and_estimates() {
        assert_eq!(bytes(0), "0 B");
        assert_eq!(bytes(1536), "1.5 KB");
        assert_eq!(bytes(3 * GB), "3.00 GB");
        assert_eq!(free(5 * GB + 1), "5 GB");
        assert_eq!(estimate_songs(3 * GB, 4 * 1024 * 1024), 770);
        assert_eq!(estimate_songs(1, 4), 1);
        assert_eq!(category("ru", 21), "one");
        assert_eq!(category("ru", 3), "few");
        assert_eq!(category("en", 2), "other");
    }
}
