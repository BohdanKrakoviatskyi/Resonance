//! What Discord is told (`syncActivity` of `electron/discord.ts`).

use serde_json::{Map, Value, json};

use crate::{
    player::PlayerStatus,
    state::{
        discord_settings_store::{DiscordValues, StatusDisplayType},
        share_store::{ShareKind, share_url},
    },
};

const DOWNLOAD_URL: &str = "https://github.com/BohdanKrakoviatskyi/Resonance/releases/latest";
const MAX_TEXT: usize = 128;
const MAX_IMAGE_URL: usize = 256;

/// The player as Discord shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Listening {
    pub status: PlayerStatus,
    /// Empty for a file on this device.
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub artist_id: Option<String>,
    pub album: Option<String>,
    pub cover_url: String,
    pub artist_image_url: Option<String>,
    pub position_ms: u64,
    pub duration_ms: u64,
}

fn text(value: &str) -> Option<String> {
    let trimmed = value.trim();
    match trimmed.chars().count() {
        0 => None,
        // Discord refuses a single character
        1 => Some(format!("{trimmed} ")),
        _ => Some(trimmed.chars().take(MAX_TEXT).collect()),
    }
}

fn image(url: &str) -> Option<&str> {
    (url.len() <= MAX_IMAGE_URL && url.starts_with("https://")).then_some(url)
}

/// The activity for `listening` at `now_ms` (Unix); `None` clears the presence.
///
/// The original keeps an idle card only with a profile link; there are no profiles now.
pub fn activity(
    settings: &DiscordValues,
    listening: Option<&Listening>,
    now_ms: i64,
) -> Option<Value> {
    if !settings.enabled {
        return None;
    }
    let playing = listening?;
    if matches!(playing.status, PlayerStatus::Idle | PlayerStatus::Error) {
        return None;
    }
    let paused = playing.status == PlayerStatus::Paused;
    if paused && !settings.show_paused {
        return None;
    }
    let title = text(&playing.title).unwrap_or_else(|| "Unknown Title".into());
    let artist = text(&playing.artist).unwrap_or_else(|| "Unknown Artist".into());
    let mark = |line: &str| {
        if paused {
            format!("{line} (Paused)")
        } else {
            line.to_owned()
        }
    };
    // `status_display_type`: 0 the name, 1 the state line, 2 the details line
    let (name, details, state, display) = match settings.status_display_type {
        StatusDisplayType::Title => (title.clone(), mark(&title), artist.clone(), 2),
        StatusDisplayType::App => ("Resonance".into(), title.clone(), mark(&artist), 0),
        StatusDisplayType::ArtistTitle => {
            let both = format!("{artist} - {title}");
            (both.clone(), title.clone(), mark(&both), 1)
        }
        StatusDisplayType::TitleArtist => {
            let both = format!("{title} - {artist}");
            (both.clone(), mark(&both), artist.clone(), 2)
        }
        StatusDisplayType::Artist => (artist.clone(), title.clone(), mark(&artist), 1),
    };

    let mut activity = Map::new();
    activity.insert("type".into(), json!(2));
    activity.insert(
        "name".into(),
        json!(text(&name).unwrap_or_else(|| "Resonance".into())),
    );
    activity.insert("details".into(), json!(text(&details)));
    activity.insert("state".into(), json!(text(&state)));
    activity.insert("status_display_type".into(), json!(display));

    if playing.status == PlayerStatus::Playing && settings.show_time && playing.duration_ms > 0 {
        let start = now_ms - playing.position_ms.min(playing.duration_ms) as i64;
        let end = start + playing.duration_ms as i64;
        activity.insert("timestamps".into(), json!({ "start": start, "end": end }));
    }

    let mut assets = Map::new();
    if settings.show_artwork
        && let Some(cover) = image(&playing.cover_url)
    {
        assets.insert("large_image".into(), json!(cover));
        let album = playing.album.as_deref().unwrap_or(&playing.title);
        assets.insert(
            "large_text".into(),
            json!(text(album).unwrap_or_else(|| "Resonance".into())),
        );
    }
    if settings.show_artist_small_image
        && let Some(photo) = playing.artist_image_url.as_deref().and_then(image)
    {
        if assets.contains_key("large_image") {
            assets.insert("small_image".into(), json!(photo));
            assets.insert("small_text".into(), json!(artist));
        } else {
            assets.insert("large_image".into(), json!(photo));
        }
    }
    if !assets.is_empty() {
        activity.insert("assets".into(), Value::Object(assets));
    }

    let mut buttons = Vec::new();
    if settings.show_button
        && let Some(url) = share_url(ShareKind::Track, &playing.track_id)
    {
        activity.insert("details_url".into(), json!(url));
        if let Some(artist) = playing
            .artist_id
            .as_deref()
            .and_then(|id| share_url(ShareKind::Artist, id))
        {
            activity.insert("state_url".into(), json!(artist));
        }
        buttons.push(json!({ "label": "Listen on Resonance", "url": url }));
    }
    if settings.show_download_button {
        buttons.push(json!({ "label": "Download Resonance", "url": DOWNLOAD_URL }));
    }
    if !buttons.is_empty() {
        buttons.truncate(2);
        activity.insert("buttons".into(), Value::Array(buttons));
    }
    Some(Value::Object(activity))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> DiscordValues {
        DiscordValues {
            enabled: true,
            status_display_type: StatusDisplayType::Artist,
            show_artwork: true,
            show_artist_small_image: true,
            show_time: true,
            show_paused: true,
            show_button: true,
            show_download_button: true,
            show_profile_link: false,
            show_idle: true,
        }
    }

    fn listening() -> Listening {
        Listening {
            status: PlayerStatus::Playing,
            track_id: "abc".into(),
            title: "Song".into(),
            artist: "Band".into(),
            artist_id: Some("UC1".into()),
            album: Some("Record".into()),
            cover_url: "https://lh3.googleusercontent.com/x=w544-h544".into(),
            artist_image_url: Some("https://yt3.ggpht.com/a=s544".into()),
            position_ms: 10_000,
            duration_ms: 200_000,
        }
    }

    #[test]
    fn playing_has_a_timeline_art_and_two_buttons() {
        let built = activity(&settings(), Some(&listening()), 1_000_000).unwrap();
        assert_eq!(built["type"], 2);
        assert_eq!(built["name"], "Band");
        assert_eq!(built["details"], "Song");
        assert_eq!(built["timestamps"]["start"], 990_000);
        assert_eq!(built["timestamps"]["end"], 1_190_000);
        assert_eq!(built["assets"]["large_text"], "Record");
        assert_eq!(built["assets"]["small_text"], "Band");
        assert_eq!(
            built["details_url"],
            "https://music.youtube.com/watch?v=abc"
        );
        assert_eq!(built["state_url"], "https://music.youtube.com/channel/UC1");
        assert_eq!(built["buttons"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn paused_says_so_without_a_timeline_or_clears() {
        let mut paused = listening();
        paused.status = PlayerStatus::Paused;
        let mut chosen = settings();
        chosen.status_display_type = StatusDisplayType::TitleArtist;
        let built = activity(&chosen, Some(&paused), 0).unwrap();
        assert_eq!(built["details"], "Song - Band (Paused)");
        assert_eq!(built["status_display_type"], 2);
        assert!(built.get("timestamps").is_none());
        chosen.show_paused = false;
        assert_eq!(activity(&chosen, Some(&paused), 0), None);
    }

    #[test]
    fn nothing_playing_or_disabled_clears() {
        assert_eq!(activity(&settings(), None, 0), None);
        let mut off = settings();
        off.enabled = false;
        assert_eq!(activity(&off, Some(&listening()), 0), None);
    }

    #[test]
    fn local_files_and_short_names() {
        let mut local = listening();
        local.track_id = String::new();
        local.artist_id = None;
        local.title = "X".into();
        local.cover_url = "file:///cover.png".into();
        let built = activity(&settings(), Some(&local), 0).unwrap();
        assert_eq!(built["details"], "X ");
        assert!(built.get("details_url").is_none());
        assert_eq!(
            built["assets"]["large_image"],
            "https://yt3.ggpht.com/a=s544"
        );
        assert_eq!(built["buttons"].as_array().unwrap().len(), 1);
    }
}
