//! The local profile: `profile/model/profileDraft.ts` rules and the settings of
//! `profile/api/profileModules.ts`.

use std::path::{Path, PathBuf};

use gpui::App;
use serde::{Deserialize, Serialize};

use super::{Notify, Services, YoutubeLibrary, field, list, local::write_atomic, stored_map};
use crate::{
    innertube::account::AccountInfo,
    state::services::MusicService,
    storage,
};

const STORAGE_KEY: &str = "resonance_profile_v1";
pub const DISPLAY_NAME_MAX: usize = 64;
pub const BIO_MAX: usize = 300;
pub const MAX_PINNED_PLAYLISTS: usize = 4;
pub const MAX_SAVED_ALBUMS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileDraftError {
    DisplayNameEmpty,
    DisplayNameLong,
    UsernameInvalid,
    BioLong,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProfileRange {
    Week,
    #[default]
    Month,
    All,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProfileDraft {
    pub display_name: String,
    pub username: String,
    pub bio: String,
}

/// Whether a bio fits, for a profile whose name and handle come from a YouTube account.
pub fn bio_fits(bio: &str) -> bool {
    bio.trim().chars().count() <= BIO_MAX
}

pub fn validate_draft(draft: &ProfileDraft) -> Vec<ProfileDraftError> {
    let mut errors = Vec::new();
    let name = draft.display_name.trim().chars().count();
    if name == 0 {
        errors.push(ProfileDraftError::DisplayNameEmpty);
    } else if name > DISPLAY_NAME_MAX {
        errors.push(ProfileDraftError::DisplayNameLong);
    }
    let username = draft.username.trim().to_lowercase();
    let valid = (3..=30).contains(&username.len())
        && username
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    if !valid {
        errors.push(ProfileDraftError::UsernameInvalid);
    }
    if draft.bio.trim().chars().count() > BIO_MAX {
        errors.push(ProfileDraftError::BioLong);
    }
    errors
}

/// Which picture of the profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileImage {
    Avatar,
    Banner,
}

/// `file://` address of a picture on disk.
pub fn file_url(path: &Path) -> String {
    format!("file://{}", path.display())
}

/// The signed-in YouTube Music account, when that is the service the app shows. Somebody who
/// listens on SoundCloud keeps the profile this computer has.
pub fn account(youtube: &YoutubeLibrary, service: MusicService) -> Option<&AccountInfo> {
    (service == MusicService::Youtube)
        .then(|| youtube.profile())
        .flatten()
}

/// The person at this computer: the account's own name, handle and picture when one is shown, or
/// the profile kept here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Identity {
    pub name: String,
    pub username: String,
    pub avatar: Option<String>,
    pub on_youtube: bool,
}

impl Identity {
    /// The account's own name, handle and picture; the stored profile when there is no account.
    pub fn resolve(account: Option<&AccountInfo>, profile: &Profile) -> Self {
        match account.filter(|account| !account.name.trim().is_empty()) {
            Some(account) => Self {
                name: account.name.trim().to_owned(),
                username: account
                    .handle
                    .as_deref()
                    .map(|handle| handle.trim().trim_start_matches('@').to_owned())
                    .unwrap_or_default(),
                avatar: account.avatar_url.clone(),
                on_youtube: true,
            },
            None => Self {
                name: profile.display_name.clone(),
                username: profile.username.clone(),
                avatar: profile.avatar_path.as_deref().map(file_url),
                on_youtube: false,
            },
        }
    }

    /// Whose profile the app shows right now.
    pub fn read(cx: &App) -> Self {
        let profile = Profile::global(cx).read(cx);
        let youtube = YoutubeLibrary::global(cx).read(cx);
        let service = Services::global(cx).read(cx).current(cx);
        Self::resolve(account(youtube, service), profile)
    }
}

/// The profile of the person at this computer.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub display_name: String,
    pub username: String,
    pub bio: String,
    pub avatar_path: Option<PathBuf>,
    pub banner_path: Option<PathBuf>,
    pub name_font: Option<String>,
    /// Two shown columns, then two hidden; empty until the person rearranges.
    pub layout: Vec<Vec<String>>,
    pub pinned_playlist_ids: Vec<String>,
    pub saved_album_ids: Vec<String>,
    pub range: ProfileRange,
}

global_store!(Profile);

impl Profile {
    pub(super) fn load() -> Self {
        let saved = stored_map(STORAGE_KEY);
        let text = |name| field::<String>(&saved, name).unwrap_or_default();
        let existing = |name| field::<PathBuf>(&saved, name).filter(|path| path.is_file());
        Self {
            display_name: text("displayName"),
            username: text("username"),
            bio: text("bio"),
            avatar_path: existing("avatarPath"),
            banner_path: existing("bannerPath"),
            name_font: field(&saved, "nameFont"),
            layout: list(&saved, "layout"),
            pinned_playlist_ids: list(&saved, "pinnedPlaylistIds"),
            saved_album_ids: list(&saved, "savedAlbumIds"),
            range: field(&saved, "range").unwrap_or_default(),
        }
    }

    pub fn draft(&self) -> ProfileDraft {
        ProfileDraft {
            display_name: self.display_name.clone(),
            username: self.username.clone(),
            bio: self.bio.clone(),
        }
    }

    pub fn save_draft(
        &mut self,
        draft: &ProfileDraft,
        cx: &mut impl Notify,
    ) -> Result<(), Vec<ProfileDraftError>> {
        let errors = validate_draft(draft);
        if !errors.is_empty() {
            return Err(errors);
        }
        self.display_name = draft.display_name.trim().into();
        self.username = draft.username.trim().to_lowercase();
        self.bio = draft.bio.trim().into();
        self.save(cx);
        Ok(())
    }

    /// The bio alone, for a profile whose name and handle belong to a YouTube account.
    pub fn set_bio(&mut self, bio: &str, cx: &mut impl Notify) {
        self.bio = bio.trim().to_owned();
        self.save(cx);
    }

    /// Stores picture bytes in the data directory, or removes the picture with `None`.
    /// Writes a file: pass already downscaled bytes.
    pub fn set_image(
        &mut self,
        which: ProfileImage,
        image: Option<(&[u8], &str)>,
        cx: &mut impl Notify,
    ) -> std::io::Result<()> {
        let path = match image {
            Some((bytes, extension)) => {
                let dir = storage::data_dir().join("profile");
                std::fs::create_dir_all(&dir)?;
                // a new name each time, so image caches see the change
                let path = dir.join(format!("{}.{extension}", super::uuid_v4()));
                write_atomic(&path, bytes)?;
                Some(path)
            }
            None => None,
        };
        let slot = match which {
            ProfileImage::Avatar => &mut self.avatar_path,
            ProfileImage::Banner => &mut self.banner_path,
        };
        if let Some(old) = std::mem::replace(slot, path)
            && let Err(error) = std::fs::remove_file(&old)
        {
            log::warn!("old profile picture: {error}");
        }
        self.save(cx);
        Ok(())
    }

    pub fn set_name_font(&mut self, font: Option<String>, cx: &mut impl Notify) {
        self.name_font = font;
        self.save(cx);
    }

    pub fn set_layout(&mut self, layout: Vec<Vec<String>>, cx: &mut impl Notify) {
        self.layout = layout;
        self.save(cx);
    }

    pub fn set_pinned_playlists(&mut self, mut ids: Vec<String>, cx: &mut impl Notify) {
        ids.truncate(MAX_PINNED_PLAYLISTS);
        self.pinned_playlist_ids = ids;
        self.save(cx);
    }

    pub fn set_saved_albums(&mut self, mut ids: Vec<String>, cx: &mut impl Notify) {
        ids.truncate(MAX_SAVED_ALBUMS);
        self.saved_album_ids = ids;
        self.save(cx);
    }

    pub fn set_range(&mut self, range: ProfileRange, cx: &mut impl Notify) {
        self.range = range;
        self.save(cx);
    }

    fn save(&self, cx: &mut impl Notify) {
        storage::save(STORAGE_KEY, self);
        cx.changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_the_draft() {
        let mut draft = ProfileDraft {
            display_name: " ".into(),
            username: "A!".into(),
            bio: "x".repeat(BIO_MAX + 1),
        };
        use ProfileDraftError::*;
        assert_eq!(
            validate_draft(&draft),
            [DisplayNameEmpty, UsernameInvalid, BioLong]
        );
        draft = ProfileDraft {
            display_name: "Me".into(),
            username: " Me_1 ".into(),
            bio: String::new(),
        };
        assert!(validate_draft(&draft).is_empty());
    }

    fn person(name: &str, handle: Option<&str>) -> AccountInfo {
        AccountInfo {
            name: name.into(),
            handle: handle.map(str::to_owned),
            avatar_url: Some("https://example.com/avatar.jpg".into()),
            ..Default::default()
        }
    }

    fn kept_here() -> Profile {
        Profile {
            display_name: "Local".into(),
            username: "local".into(),
            avatar_path: Some(PathBuf::from("/tmp/me.png")),
            ..Default::default()
        }
    }

    #[test]
    fn shows_the_account_of_the_person_signed_in() {
        let identity = Identity::resolve(Some(&person("Mira", Some("@mira_k"))), &kept_here());
        assert_eq!(identity.name, "Mira");
        assert_eq!(identity.username, "mira_k");
        assert_eq!(
            identity.avatar.as_deref(),
            Some("https://example.com/avatar.jpg")
        );
        assert!(identity.on_youtube);
    }

    #[test]
    fn an_account_without_a_handle_keeps_its_name_and_picture() {
        let identity = Identity::resolve(Some(&person("Mira", None)), &kept_here());
        assert_eq!(identity.name, "Mira");
        assert_eq!(identity.username, "");
        assert!(identity.avatar.is_some());
        assert!(identity.on_youtube);
    }

    #[test]
    fn keeps_the_profile_kept_here_without_an_account() {
        let identity = Identity::resolve(None, &kept_here());
        assert_eq!(identity.name, "Local");
        assert_eq!(identity.username, "local");
        assert_eq!(identity.avatar.as_deref(), Some("file:///tmp/me.png"));
        assert!(!identity.on_youtube);
    }

    #[test]
    fn the_account_counts_only_while_youtube_is_shown() {
        let mut youtube = YoutubeLibrary::default();
        youtube.with_account_for_tests(person("Mira", Some("@mira_k")), Vec::new(), Vec::new());
        assert!(account(&youtube, MusicService::Youtube).is_some());
        assert!(account(&youtube, MusicService::SoundCloud).is_none());
    }

    #[test]
    fn a_bio_stays_within_its_length() {
        assert!(bio_fits(""));
        assert!(bio_fits(&"x".repeat(BIO_MAX)));
        assert!(!bio_fits(&"x".repeat(BIO_MAX + 1)));
    }
}
