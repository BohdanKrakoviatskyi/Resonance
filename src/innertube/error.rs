//! What an InnerTube call can fail with.

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum Error {
    #[error("the service is unreachable: {0}")]
    Network(String),
    #[error("{endpoint} failed with HTTP {status}")]
    Http { endpoint: String, status: u16 },
    #[error("unexpected answer: {0}")]
    Parse(String),
    #[error("not found")]
    NotFound,
    #[error("{0}")]
    Unplayable(String),
    /// YouTube turned the connection away, in a new session too; the track may be fine.
    #[error("YouTube refused every audio stream from this network ({0})")]
    Refused(String),
    /// SoundCloud offers the track only as a DRM protected stream.
    #[error("SoundCloud offers this track only as a protected stream")]
    Protected,
    #[error("this needs a YouTube account")]
    SignInRequired,
    #[error("this needs a SoundCloud account")]
    SoundCloudSignInRequired,
}

impl Error {
    pub fn http(endpoint: impl Into<String>, status: u16) -> Self {
        match status {
            404 => Self::NotFound,
            _ => Self::Http {
                endpoint: endpoint.into(),
                status,
            },
        }
    }

    /// The i18n key of the text shown to the user.
    pub fn message_key(&self) -> &'static str {
        match self {
            Self::Network(_) => "offline.issue_offline_title",
            Self::NotFound => "collection.not_found",
            Self::Refused(_) => "player.youtube_refused_title",
            Self::Protected => "player.soundcloud_protected_title",
            Self::SignInRequired => "settings.youtube.sign_in",
            Self::SoundCloudSignInRequired => "sign_in_window.expired",
            Self::Http { .. } | Self::Parse(_) | Self::Unplayable(_) => "playlist.load_failed_desc",
        }
    }

    pub fn is_retryable(&self) -> bool {
        matches!(self, Self::Network(_))
            || matches!(self, Self::Http { status, .. } if *status >= 500 || *status == 429)
    }
}

impl From<reqwest::Error> for Error {
    fn from(error: reqwest::Error) -> Self {
        if error.is_decode() {
            Self::Parse(error.without_url().to_string())
        } else {
            Self::Network(error.without_url().to_string())
        }
    }
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Self::Parse(error.to_string())
    }
}

impl From<crate::runtime::IoStopped> for Error {
    fn from(error: crate::runtime::IoStopped) -> Self {
        Self::Network(error.to_string())
    }
}
