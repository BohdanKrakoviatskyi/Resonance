//! The YouTube clients we talk as: `client.ts` and `playbackProfiles.ts`.
//!
//! None of them needs cookies. Only [`TV_ACCOUNT`] carries authorization (an OAuth bearer).

/// A client InnerTube knows: its name, version and the origin it talks to.
#[derive(Debug, PartialEq)]
pub struct Profile {
    pub name: &'static str,
    pub version: &'static str,
    /// The numeric `x-youtube-client-name`.
    pub id: &'static str,
    pub origin: &'static str,
    pub user_agent: Option<&'static str>,
    /// Extra fields of `context.client`.
    pub context: &'static [(&'static str, &'static str)],
    pub android_sdk: Option<u32>,
    /// Requests carry the signed-in account's OAuth header.
    pub accepts_oauth: bool,
}

const MUSIC: &str = "https://music.youtube.com";
const YOUTUBE: &str = "https://www.youtube.com";

/// YouTube Music's web client: search, browse, next, queue, suggestions. No authorization.
/// Bump `version` when every request starts to fail with 400.
pub static WEB_REMIX: Profile = Profile {
    name: "WEB_REMIX",
    version: "1.20260911.08.00",
    id: "67",
    origin: MUSIC,
    user_agent: None,
    context: &[],
    android_sdk: None,
    accepts_oauth: false,
};

/// youtube.com: channel pages. No authorization.
pub static WEB: Profile = Profile {
    name: "WEB",
    version: "2.20260910.00.00",
    id: "1",
    origin: YOUTUBE,
    user_agent: None,
    context: &[],
    android_sdk: None,
    accepts_oauth: false,
};

/// `player`: direct audio urls without a JS player or PoToken. No authorization.
pub static VISIONOS: Profile = Profile {
    name: "VISIONOS",
    version: "1.02",
    id: "101",
    origin: YOUTUBE,
    user_agent: Some(
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15",
    ),
    context: &[
        ("osName", "visionOS"),
        ("osVersion", "26.5.23O471"),
        ("deviceMake", "Apple"),
        ("deviceModel", "RealityDevice17,1"),
    ],
    android_sdk: None,
    accepts_oauth: false,
};

/// `player`: direct audio urls, the fallback of [`VISIONOS`]. No authorization.
pub static ANDROID_VR: Profile = Profile {
    name: "ANDROID_VR",
    version: "1.65.10",
    id: "28",
    origin: YOUTUBE,
    user_agent: Some(
        "com.google.android.apps.youtube.vr.oculus/1.65.10 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
    ),
    context: &[
        ("osName", "Android"),
        ("osVersion", "12L"),
        ("deviceMake", "Oculus"),
        ("deviceModel", "Quest 3"),
    ],
    android_sdk: Some(32),
    accepts_oauth: false,
};

/// The TV client of a signed-in account: liked songs, own playlists, account info. **Needs OAuth.**
pub static TV_ACCOUNT: Profile = Profile {
    name: "TVHTML5",
    version: "7.20260707.07.00",
    id: "7",
    origin: YOUTUBE,
    user_agent: Some(
        "Mozilla/5.0 (ChromiumStylePlatform) Cobalt/25.lts.30.1034943-gold (unlike Gecko), Unknown_TV_Unknown_0/Unknown (Unknown, Unknown)",
    ),
    context: &[],
    android_sdk: None,
    accepts_oauth: true,
};
