//! `PlaybackTab.tsx`.

use gpui::{App, Context, IntoElement, Render, SharedString, Subscription, Window, prelude::*, px};

use crate::{
    features::settings::controls::{SegmentedControl, SettingRow, SettingSection},
    i18n::t,
    player::{DoubleClick, Player, SYSTEM_DEFAULT_DEVICE_ID},
    ui::{MenuSelect, SelectOption, ToggleSwitch},
};

/// Autoplay, clicks, startup and the audio output.
pub struct PlaybackTab {
    _player: Subscription,
}

impl PlaybackTab {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            _player: cx.observe(&Player::global(cx), |_, _, cx| cx.notify()),
        }
    }
}

fn player(cx: &mut App, change: impl FnOnce(&mut Player, &mut Context<Player>)) {
    Player::global(cx).update(cx, change);
}

impl Render for PlaybackTab {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = Player::global(cx);
        let player_ref = entity.read(cx);
        let state = player_ref.state();
        let (autoplay, double_click, resume, pause) = (
            state.autoplay_similar,
            state.double_click,
            state.resume_on_start,
            state.pause_on_device_change,
        );
        let system_default = t("settings.audio.output_device.system_default");
        let default_label: SharedString = match player_ref.default_output_label() {
            Some(label) => format!("{system_default} ({label})").into(),
            None => system_default,
        };
        let devices = player_ref.output_devices();
        // a device that is gone shows as the system default
        let selected = if devices
            .iter()
            .any(|device| device.id == state.output_device)
        {
            state.output_device.clone()
        } else {
            SYSTEM_DEFAULT_DEVICE_ID.to_owned()
        };
        let outputs: Vec<SelectOption<String>> = std::iter::once(SelectOption::new(
            SYSTEM_DEFAULT_DEVICE_ID.to_owned(),
            default_label,
        ))
        .chain(devices.iter().map(|device| {
            SelectOption::new(device.id.clone(), SharedString::from(device.label.clone()))
        }))
        .collect();

        SettingSection::new()
            .row(
                SettingRow::keyed(
                    "settings.autoplay_similar.title",
                    "settings.autoplay_similar.description",
                )
                .control(
                    ToggleSwitch::new("autoplay-similar", autoplay).on_change(|on, _, cx| {
                        player(cx, |player, cx| player.set_autoplay_similar(on, cx))
                    }),
                ),
            )
            .row(
                SettingRow::keyed(
                    "settings.track_double_click.title",
                    "settings.track_double_click.description",
                )
                .control(
                    SegmentedControl::new("track-double-click", double_click)
                        .option(DoubleClick::Play, t("settings.track_double_click.play"))
                        .option(DoubleClick::Next, t("common.play_next"))
                        .option(DoubleClick::Queue, t("settings.track_double_click.queue"))
                        .on_change(|&behavior, _, cx| {
                            player(cx, |player, cx| player.set_double_click(behavior, cx))
                        }),
                ),
            )
            .row(
                SettingRow::keyed(
                    "settings.default_playback_context.title",
                    "settings.default_playback_context.description",
                )
                .control(
                    SegmentedControl::new("default-playback-context", resume)
                        .option(true, t("settings.default_playback_context.resume"))
                        .option(false, t("settings.default_playback_context.empty"))
                        .on_change(|&resume, _, cx| {
                            player(cx, |player, cx| player.set_resume_on_start(resume, cx))
                        }),
                ),
            )
            .row(
                SettingRow::keyed(
                    "settings.audio.output_device.title",
                    "settings.audio.output_device.description",
                )
                .control(
                    MenuSelect::new("output-device", selected)
                        .options(outputs)
                        .on_change(|device: &String, _, cx| {
                            let device = device.clone();
                            player(cx, |player, cx| player.set_output_device(device, cx))
                        })
                        .min_w(px(180.))
                        .max_w(px(260.)),
                ),
            )
            .row(
                SettingRow::keyed(
                    "settings.audio.pause_on_device_change.title",
                    "settings.audio.pause_on_device_change.description",
                )
                .control(
                    ToggleSwitch::new("pause-on-device-change", pause).on_change(|on, _, cx| {
                        player(cx, |player, cx| player.set_pause_on_device_change(on, cx))
                    }),
                ),
            )
    }
}
