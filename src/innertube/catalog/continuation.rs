//! Continuation tokens (`continuation.ts`).

use serde_json::{Value, json};

use super::transport::Transport;
use crate::innertube::{
    Result,
    json::{find_object, object, trimmed},
};

fn command_token(endpoint: Option<&Value>) -> Option<&str> {
    trimmed(object(endpoint?, "continuationCommand")?, "token")
}

/// The continuation token of a browse answer, wherever youtube put it this time.
pub fn extract_continuation_token(body: &Value) -> Option<String> {
    command_token(
        find_object(body, "continuationItemRenderer")
            .and_then(|item| item.get("continuationEndpoint")),
    )
    .or_else(|| trimmed(find_object(body, "continuationCommand")?, "token"))
    .or_else(|| command_token(find_object(body, "continuationEndpoint")))
    .or_else(|| trimmed(find_object(body, "nextContinuationData")?, "continuation"))
    .or_else(|| trimmed(find_object(body, "reloadContinuationData")?, "continuation"))
    .map(str::to_owned)
}

/// The next page of a browse answer, the token in the body (the style of the original).
pub async fn fetch_continuation(transport: &impl Transport, token: &str) -> Result<Value> {
    transport
        .post("browse", json!({ "continuation": token }))
        .await
}
