//! Embedded icons, images, fonts, and the http client behind `img("https://…")`.

use std::{borrow::Cow, sync::Arc};

use futures::{FutureExt, future::BoxFuture};
use gpui::{App, AssetSource, SharedString};
use http_client::{AsyncBody, HttpClient, Request, Response, Url, http::HeaderValue};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "assets"]
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        Ok(Self::get(path).map(|file| file.data))
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(Self::iter()
            .filter(|name| name.starts_with(path))
            .map(|name| SharedString::from(name.to_string()))
            .collect())
    }
}

pub fn load_fonts(cx: &App) -> anyhow::Result<()> {
    let fonts = Assets::iter()
        .filter(|name| name.starts_with("fonts/") && name.ends_with(".ttf"))
        .filter_map(|name| Assets::get(&name).map(|file| file.data))
        .collect();
    cx.text_system().add_fonts(fonts)
}

/// Loads cover art for GPUI's `img()`.
pub struct ImageHttpClient(reqwest::Client);

impl ImageHttpClient {
    pub fn new() -> anyhow::Result<Arc<Self>> {
        Ok(Arc::new(Self(
            reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(20))
                .build()?,
        )))
    }
}

impl HttpClient for ImageHttpClient {
    fn user_agent(&self) -> Option<&HeaderValue> {
        None
    }

    fn proxy(&self) -> Option<&Url> {
        None
    }

    fn send(
        &self,
        request: Request<AsyncBody>,
    ) -> BoxFuture<'static, anyhow::Result<Response<AsyncBody>>> {
        let client = self.0.clone();
        let method = request.method().as_str().to_owned();
        let url = request.uri().to_string();
        async move {
            anyhow::ensure!(method == "GET", "only GET is supported for images");
            let (status, body) = crate::runtime::io(async move {
                let response = client.get(url).send().await?;
                let status = response.status().as_u16();
                anyhow::Ok((status, response.bytes().await?))
            })
            .await??;
            Ok(Response::builder()
                .status(status)
                .body(AsyncBody::from(body.to_vec()))?)
        }
        .boxed()
    }
}
