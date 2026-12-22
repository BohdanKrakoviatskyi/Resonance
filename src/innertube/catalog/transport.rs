//! What the catalog talks through: InnerTube itself, or recorded answers in tests.

use std::future::Future;

use serde_json::Value;

use crate::innertube::{
    RequestOptions, Result, post_as,
    profiles::{Profile, WEB_REMIX},
};

/// One InnerTube request.
pub trait Transport: Sync {
    fn send(
        &self,
        profile: &'static Profile,
        endpoint: &str,
        body: Value,
        query: &str,
    ) -> impl Future<Output = Result<Value>> + Send;

    /// A request to YouTube Music.
    fn post(&self, endpoint: &str, body: Value) -> impl Future<Output = Result<Value>> + Send {
        self.send(&WEB_REMIX, endpoint, body, "")
    }
}

/// The real InnerTube.
pub struct Live;

impl Transport for Live {
    async fn send(
        &self,
        profile: &'static Profile,
        endpoint: &str,
        body: Value,
        query: &str,
    ) -> Result<Value> {
        post_as(profile, endpoint, body, RequestOptions { query }).await
    }
}
