//! Port of `share/store/shareStore.ts`. Links point at music.youtube.com; incoming shares from
//! friends (`sharesStore.ts`) do not exist.

use gpui::{App, ClipboardItem};

use super::{
    Notify,
    modal_store::{Modal, Modals},
};

const MAX_TEXT: usize = 300;
const MAX_ARTWORK_URL: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareKind {
    Artist,
    Album,
    Playlist,
    Track,
    Profile,
}

/// What a share dialog shows.
#[derive(Clone, Debug, PartialEq)]
pub struct SharedItem {
    pub kind: ShareKind,
    pub item_id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub artwork_url: Option<String>,
}

/// The public link; `None` for what exists only on this device.
pub fn share_url(kind: ShareKind, id: &str) -> Option<String> {
    if id.is_empty() || id.starts_with("local:") || id.starts_with("sc:") || is_user_playlist_id(id)
    {
        return None;
    }
    let path = match kind {
        ShareKind::Track => "watch?v=",
        ShareKind::Artist => "channel/",
        ShareKind::Album => "browse/",
        ShareKind::Playlist => "playlist?list=",
        ShareKind::Profile => return None,
    };
    let id = match kind {
        ShareKind::Playlist => id.strip_prefix("VL").unwrap_or(id),
        _ => id,
    };
    Some(format!("https://music.youtube.com/{path}{id}"))
}

/// Playlists of this library have uuid ids.
fn is_user_playlist_id(id: &str) -> bool {
    id.len() == 36
        && id.char_indices().all(|(ix, c)| match ix {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// The last shared item.
#[derive(Default)]
pub struct Share {
    pub item: Option<SharedItem>,
}

global_store!(Share);

fn cut(text: &str) -> String {
    text.chars().take(MAX_TEXT).collect()
}

impl Share {
    fn set_item(&mut self, mut item: SharedItem, cx: &mut impl Notify) {
        item.title = cut(&item.title);
        if item.title.is_empty() {
            item.title = item.item_id.clone();
        }
        item.subtitle = item.subtitle.as_deref().map(cut).filter(|s| !s.is_empty());
        item.artwork_url = item
            .artwork_url
            .filter(|url| url.starts_with("https://") && url.len() <= MAX_ARTWORK_URL);
        self.item = Some(item);
        cx.changed();
    }
}

/// Copies the link and opens the share dialog; `false` when the item has no public link.
pub fn open_share(item: SharedItem, cx: &mut App) -> bool {
    let Some(url) = share_url(item.kind, &item.item_id) else {
        return false;
    };
    cx.write_to_clipboard(ClipboardItem::new_string(url));
    let share = Share::global(cx);
    share.update(cx, |share, cx| share.set_item(item, cx));
    if let Some(item) = share.read(cx).item.clone() {
        Modals::global(cx).update(cx, |modals, cx| modals.show(Modal::Share(item), cx));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_point_at_youtube_music() {
        assert_eq!(
            share_url(ShareKind::Playlist, "VLPL1").as_deref(),
            Some("https://music.youtube.com/playlist?list=PL1")
        );
        assert_eq!(share_url(ShareKind::Track, "local:abc"), None);
        assert_eq!(
            share_url(ShareKind::Playlist, &super::super::uuid_v4()),
            None
        );
    }
}
