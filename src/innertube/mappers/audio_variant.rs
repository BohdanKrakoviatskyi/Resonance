//! What a greyed out or video row plays (`audioVariant.ts`).

use serde_json::Value;

use crate::{
    innertube::json::{object, str_of},
    models::AudioVariant,
};

const GREYED_OUT: &str = "MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT";

fn renderer_of(raw: &Value) -> &Value {
    object(raw, "musicResponsiveListItemRenderer").unwrap_or(raw)
}

fn is_greyed_out(renderer: &Value) -> bool {
    str_of(renderer, "musicItemRendererDisplayPolicy") == Some(GREYED_OUT)
}

/// A greyed out row without a play endpoint or a menu: a track that is not out yet. A
/// premium-only row keeps its menu, so it is not taken for one.
pub fn is_unplayable_row(raw: &Value) -> bool {
    let renderer = renderer_of(raw);
    is_greyed_out(renderer)
        && renderer.get("menu").is_none_or(Value::is_null)
        && !renderer.to_string().contains("\"watchEndpoint\"")
}

/// An unplayable row whose title opens the Premium upsell dialog.
pub fn is_premium_upsell_row(raw: &Value) -> bool {
    let renderer = renderer_of(raw);
    is_unplayable_row(renderer)
        && renderer
            .to_string()
            .contains("\"panelId\":\"PApremium_upsell\"")
}

pub fn audio_variant_of(raw: &Value) -> Option<AudioVariant> {
    let renderer = renderer_of(raw);
    if is_greyed_out(renderer) {
        // greyed out but playable: the album's row is premium-only, the song plays
        return (!is_unplayable_row(renderer)).then_some(AudioVariant::PremiumOnly);
    }
    renderer
        .to_string()
        .contains("\"MUSIC_VIDEO_TYPE_OMV\"")
        .then_some(AudioVariant::MusicVideo)
}
