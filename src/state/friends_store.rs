//! Port of `friends/store/{friendsStore,useFriendsStore}.ts`. Friends lived on the original
//! app's server: every list is loaded and empty, so there is nothing to accept or remove.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FriendPerson {
    pub id: String,
    pub username: Option<String>,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FriendEntry {
    pub user: FriendPerson,
    pub since: String,
    pub online: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RequestEntry {
    pub user: FriendPerson,
    pub created_at: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoadStatus {
    Loading,
    #[default]
    Ready,
    Failed,
}

/// Friends and requests; always empty.
#[derive(Default)]
pub struct Friends {
    pub friends: Vec<FriendEntry>,
    pub incoming: Vec<RequestEntry>,
    pub outgoing: Vec<RequestEntry>,
    pub friends_status: LoadStatus,
    pub requests_status: LoadStatus,
}

global_store!(Friends);
