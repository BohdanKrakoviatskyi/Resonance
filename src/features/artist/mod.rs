mod about;
mod artist_link;
mod avatar;
mod badge;
mod banner;
mod latest_release;
mod page;
mod profile_modal;
mod resolver;
mod skeleton;

#[allow(unused_imports)]
pub use artist_link::ArtistLink;
pub use avatar::ArtistAvatar;
pub use page::ArtistPage;
#[allow(unused_imports)]
pub use profile_modal::ArtistProfileModal;
#[allow(unused_imports)]
pub use resolver::resolve_artist_id;
#[allow(unused_imports)]
pub use skeleton::ArtistPageSkeleton;
