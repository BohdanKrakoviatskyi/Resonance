//! Port of `library/store/{importStore,importPendingTrack}.ts` and
//! `services/import/manager/*`, for YouTube playlists and videos.

use gpui::{App, Context, EventEmitter, Task};

use super::{
    library::Library,
    modal_store::{Modal, Modals},
    now_rfc3339, uuid_v4,
};
use crate::{
    innertube::{self, catalog},
    models::Track,
    runtime,
};

const MAX_PAGES: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportStatus {
    Queued,
    Running,
    AwaitingDecision,
    Finalizing,
    Completed,
    Failed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImportResult {
    pub total: usize,
    pub imported: usize,
    pub skipped: usize,
    pub over_limit: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportError {
    /// `NO_MATCHES`, `IMPORT_FAILED` or `FINALIZE_FAILED`.
    pub code: &'static str,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportJob {
    pub id: String,
    pub source_url: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub status: ImportStatus,
    pub requires_decision: bool,
    pub playlist_id: Option<String>,
    pub result: ImportResult,
    pub error: Option<ImportError>,
    pub created_at: String,
    pub finished_at: Option<String>,
}

/// A source track that needs the person's decision.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportReview {
    pub id: String,
    pub source_title: String,
    pub source_artists: String,
    pub proposed_track: Option<Track>,
    pub position: usize,
}

/// What an import link points at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportLink {
    /// With the `VL` prefix of a browse id.
    Playlist(String),
    Video(String),
}

/// Reads a YouTube link; the error is the text to show.
pub fn parse_import_url(raw: &str) -> Result<ImportLink, String> {
    let raw = raw.trim();
    let lower = raw.to_ascii_lowercase();
    let full = if lower.starts_with("http://") || lower.starts_with("https://") {
        raw.to_owned()
    } else {
        format!("https://{raw}")
    };
    let url = url::Url::parse(&full).map_err(|_| "Import URL must be a valid absolute URL.")?;
    let host = url.host_str().unwrap_or("").to_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    if ![
        "youtube.com",
        "m.youtube.com",
        "music.youtube.com",
        "youtu.be",
    ]
    .contains(&host)
    {
        return Err(format!("Unsupported import host: {host}."));
    }
    let query = |name: &str| {
        url.query_pairs()
            .find(|pair| pair.0 == name)
            .map(|pair| pair.1.into_owned())
            .filter(|value| !value.is_empty())
    };
    if let Some(list) = query("list") {
        let id = if list.starts_with("VL") {
            list
        } else {
            format!("VL{list}")
        };
        return Ok(ImportLink::Playlist(id));
    }
    let segments: Vec<_> = url
        .path_segments()
        .map(Iterator::collect)
        .unwrap_or_default();
    let video = if host == "youtu.be" {
        segments.first().map(|s| (*s).to_owned())
    } else {
        query("v").or_else(|| {
            let ix = segments.iter().position(|s| *s == "v" || *s == "embed")?;
            segments.get(ix + 1).map(|s| (*s).to_owned())
        })
    };
    video
        .filter(|id| id.len() == 11)
        .map(ImportLink::Video)
        .ok_or_else(|| "YouTube URL must contain a valid playlist or video identifier.".into())
}

/// Progress changes of the import.
#[derive(Clone, Debug, PartialEq)]
pub enum ImportEvent {
    Completed {
        playlist_id: String,
    },
    NeedsReview {
        job_id: String,
    },
    /// The track waiting for this playlist was added, or could not be.
    PendingTrackAdded {
        title: String,
        added: bool,
    },
    Failed,
}

/// The playlist import in progress.
#[derive(Default)]
pub struct Import {
    pub job: Option<ImportJob>,
    pub error: Option<String>,
    pub pending_track: Option<Track>,
    pub review_items: Vec<ImportReview>,
    pub approved_tracks: Vec<Track>,
    task: Option<Task<()>>,
}

global_store!(Import);

impl EventEmitter<ImportEvent> for Import {}

struct Source {
    title: String,
    description: Option<String>,
    tracks: Vec<Track>,
    total: usize,
}

impl Source {
    fn new(title: String, description: Option<String>, tracks: Vec<Track>) -> Self {
        let total = tracks.len();
        let tracks = tracks
            .into_iter()
            .filter(|t| !t.id.is_empty() && !t.unavailable)
            .collect();
        Self {
            title,
            description,
            tracks,
            total,
        }
    }
}

impl Import {
    pub fn is_polling(&self) -> bool {
        self.job.as_ref().is_some_and(|job| {
            matches!(job.status, ImportStatus::Running | ImportStatus::Finalizing)
        })
    }

    pub fn reset(&mut self, cx: &mut Context<Self>) {
        *self = Self::default();
        cx.notify();
    }

    /// Stops the running import.
    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        self.task = None;
        if self.is_polling() {
            self.job = None;
        }
        cx.notify();
    }

    /// Returns the job id, or why the link cannot be imported.
    pub fn start_import(
        &mut self,
        url: &str,
        pending_track: Option<Track>,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        self.task = None;
        let link = match parse_import_url(url) {
            Ok(link) => link,
            Err(error) => {
                self.error = Some(error.clone());
                self.pending_track = None;
                cx.notify();
                return Err(error);
            }
        };
        let job_id = format!("local-import:{}", uuid_v4());
        self.begin(job_id.clone(), url.trim().to_owned(), pending_track);
        self.task = Some(cx.spawn(async move |this, cx| {
            let loaded = match link {
                ImportLink::Video(id) => runtime::io(async move { catalog::track(&id).await })
                    .await
                    .map_err(innertube::Error::from)
                    .and_then(|r| r)
                    .map(|track| Source::new(track.title.clone(), None, vec![track])),
                ImportLink::Playlist(id) => load_playlist(id, &this, cx).await,
            };
            let _ = this.update(cx, |this, cx| this.loaded(loaded, cx));
        }));
        cx.notify();
        Ok(job_id)
    }

    fn begin(&mut self, id: String, source_url: String, pending_track: Option<Track>) {
        *self = Self {
            job: Some(ImportJob {
                id,
                source_url,
                title: None,
                description: None,
                status: ImportStatus::Running,
                requires_decision: false,
                playlist_id: None,
                result: ImportResult::default(),
                error: None,
                created_at: now_rfc3339(),
                finished_at: None,
            }),
            pending_track,
            ..Default::default()
        };
    }

    fn fail(&mut self, code: &'static str, message: String) {
        self.error = Some(message.clone());
        if let Some(job) = &mut self.job {
            job.status = ImportStatus::Failed;
            job.error = Some(ImportError { code, message });
            job.finished_at = Some(now_rfc3339());
        }
    }

    /// Takes the matched tracks: waits for decisions, or says whether to finalize now.
    fn matched(&mut self, approved: Vec<Track>, review: Vec<ImportReview>) -> bool {
        let has_candidates =
            !approved.is_empty() || review.iter().any(|item| item.proposed_track.is_some());
        if !has_candidates {
            self.fail(
                "NO_MATCHES",
                "Couldn't find these tracks on YouTube Music".into(),
            );
            return false;
        }
        self.approved_tracks = approved;
        self.review_items = review;
        if self.review_items.is_empty() {
            return true;
        }
        if let Some(job) = &mut self.job {
            job.status = ImportStatus::AwaitingDecision;
            job.requires_decision = true;
        }
        false
    }

    fn loaded(&mut self, source: innertube::Result<Source>, cx: &mut Context<Self>) {
        let source = match source {
            Ok(source) if source.total > 0 => source,
            Ok(_) => {
                self.fail(
                    "IMPORT_FAILED",
                    "No tracks found in the imported playlist. Make sure the playlist is public \
                     and contains available tracks."
                        .into(),
                );
                cx.emit(ImportEvent::Failed);
                return cx.notify();
            }
            Err(error) => {
                self.fail("IMPORT_FAILED", error.to_string());
                cx.emit(ImportEvent::Failed);
                return cx.notify();
            }
        };
        if let Some(job) = &mut self.job {
            job.title = Some(source.title).filter(|t| !t.is_empty());
            job.description = source.description;
            job.result = ImportResult {
                total: source.total,
                imported: source.tracks.len(),
                skipped: source.total - source.tracks.len(),
                over_limit: 0,
            };
        }
        // YouTube tracks are canonical: nothing to match, so nothing to review
        if self.matched(source.tracks, Vec::new()) {
            self.finalize(Vec::new(), cx);
        } else if !self.review_items.is_empty() {
            self.open_review(cx);
        } else {
            cx.emit(ImportEvent::Failed);
        }
        cx.notify();
    }

    /// Creates the playlist from the approved tracks and the reviewed ones in `decided`.
    pub fn finalize(&mut self, decided: Vec<Track>, cx: &mut Context<Self>) {
        let mut tracks = std::mem::take(&mut self.approved_tracks);
        tracks.extend(decided);
        let Some(job) = &mut self.job else { return };
        if job.status == ImportStatus::Completed {
            return;
        }
        if tracks.is_empty() {
            self.fail(
                "NO_MATCHES",
                "Couldn't find these tracks on YouTube Music".into(),
            );
            cx.emit(ImportEvent::Failed);
            return cx.notify();
        }
        job.status = ImportStatus::Finalizing;
        let title = job
            .title
            .clone()
            .unwrap_or_else(|| "Imported playlist".into());
        let description = job.description.clone();
        let library = Library::global(cx);
        let (playlist_id, outcome) = library.update(cx, |library, cx| {
            let id = library.create_playlist(&title, description.as_deref(), cx);
            let outcome = library.add_tracks(&id, tracks, cx);
            (id, outcome)
        });
        job.status = ImportStatus::Completed;
        job.requires_decision = false;
        job.playlist_id = Some(playlist_id.clone());
        job.result.imported = outcome.added;
        job.result.skipped = job.result.total.saturating_sub(outcome.added);
        job.result.over_limit = outcome.over_limit;
        job.finished_at = Some(now_rfc3339());
        self.review_items.clear();
        if let Some(track) = self.pending_track.take() {
            let title = track.title.clone();
            let added = library.update(cx, |library, cx| {
                library.add_to_playlist(&playlist_id, vec![track], cx)
            }) > 0;
            cx.emit(ImportEvent::PendingTrackAdded { title, added });
        }
        cx.emit(ImportEvent::Completed { playlist_id });
        cx.notify();
    }

    /// Opens the review dialog of the waiting job.
    pub fn open_review(&mut self, cx: &mut Context<Self>) {
        let Some(job_id) = self.job.as_ref().map(|job| job.id.clone()) else {
            return;
        };
        cx.emit(ImportEvent::NeedsReview {
            job_id: job_id.clone(),
        });
        cx.defer(move |cx: &mut App| {
            Modals::global(cx).update(cx, |modals, cx| {
                modals.show(Modal::ImportReview { job_id }, cx);
            });
        });
    }
}

/// Every page of a playlist, reporting the count as it grows.
async fn load_playlist(
    id: String,
    this: &gpui::WeakEntity<Import>,
    cx: &mut gpui::AsyncApp,
) -> innertube::Result<Source> {
    let first = runtime::io(async move { catalog::playlist(&id).await }).await??;
    let mut tracks = first.tracks;
    let mut continuation = first.continuation;
    for _ in 0..MAX_PAGES {
        let Some(token) = continuation.take() else {
            break;
        };
        let count = tracks.len();
        let title = first.title.clone();
        let _ = this.update(cx, |this, cx| {
            if let Some(job) = &mut this.job {
                job.title = Some(title);
                job.result.total = count;
                cx.notify();
            }
        });
        let (more, next) = runtime::io(async move { catalog::more_tracks(&token).await }).await??;
        if more.is_empty() {
            break;
        }
        tracks.extend(more);
        continuation = next;
    }
    Ok(Source::new(first.title, first.description, tracks))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running() -> Import {
        let mut import = Import::default();
        import.begin("local-import:1".into(), "url".into(), None);
        import
    }

    #[test]
    fn reads_youtube_links_only() {
        assert_eq!(
            parse_import_url("music.youtube.com/playlist?list=PL1"),
            Ok(ImportLink::Playlist("VLPL1".into()))
        );
        assert_eq!(
            parse_import_url("https://youtu.be/dQw4w9WgXcQ?t=1"),
            Ok(ImportLink::Video("dQw4w9WgXcQ".into()))
        );
        assert!(parse_import_url("https://open.spotify.com/playlist/x").is_err());
        assert!(parse_import_url("https://youtube.com/feed").is_err());
    }

    #[test]
    fn a_job_without_candidates_fails() {
        let mut import = running();
        assert!(import.is_polling());
        assert!(!import.matched(Vec::new(), Vec::new()));
        let job = import.job.as_ref().unwrap();
        assert_eq!(job.status, ImportStatus::Failed);
        assert_eq!(job.error.as_ref().unwrap().code, "NO_MATCHES");
        assert!(!import.is_polling());
    }

    #[test]
    fn matched_tracks_finalize_and_uncertain_ones_wait() {
        let mut import = running();
        assert!(import.matched(vec![Track::default()], Vec::new()));
        let mut import = running();
        let review = ImportReview {
            id: "r".into(),
            source_title: "t".into(),
            source_artists: "a".into(),
            proposed_track: Some(Track::default()),
            position: 0,
        };
        assert!(!import.matched(Vec::new(), vec![review]));
        assert_eq!(import.job.unwrap().status, ImportStatus::AwaitingDecision);
    }
}
