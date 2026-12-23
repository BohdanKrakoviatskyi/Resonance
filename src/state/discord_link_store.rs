//! Port of `discord/store/discordLinkStore.ts`. Linking went through the original app's server, so
//! nothing is ever linked here.

#[derive(Clone, Debug, PartialEq)]
pub struct DiscordConnection {
    pub username: String,
}

/// The linked Discord account; always none.
#[derive(Default)]
pub struct DiscordLink {
    pub connection: Option<DiscordConnection>,
    pub badges: Vec<String>,
}

global_store!(DiscordLink);
