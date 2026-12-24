//! Ports of `playerStateMachine`, `playlistShuffle.engine`, `radioPlayback` and
//! `withoutUnavailable` tests.

use std::collections::HashSet;

use super::*;

pub(in crate::player) fn track(id: &str) -> Track {
    Track {
        id: id.into(),
        title: format!("Track {id}"),
        duration_ms: 180_000,
        ..Track::default()
    }
}

fn tracks(count: usize) -> Vec<Track> {
    (1..=count).map(|i| track(&i.to_string())).collect()
}

fn ids(tracks: &[Track]) -> Vec<String> {
    tracks.iter().map(|t| t.id.clone()).collect()
}

fn current(core: &Core) -> &str {
    core.state.current_track().map_or("", |t| t.id.as_str())
}

fn play(core: &mut Core, queue: &[Track], at: usize, context: Option<&str>) {
    core.play_track(
        queue[at].clone(),
        queue.to_vec(),
        Some(at),
        context.map(|c| c.to_owned().into()),
        None,
        false,
    );
}

fn started(count: usize, at: usize) -> Core {
    let mut core = Core::default();
    play(&mut core, &tracks(count), at, None);
    core
}

fn upcoming(core: &Core) -> Vec<u32> {
    let from = core.state.current_index.unwrap() + 1;
    core.state.queue[from..]
        .iter()
        .map(|t| t.id.parse().unwrap())
        .collect()
}

fn not_hidden(_: &Track) -> bool {
    false
}

#[test]
fn playing_updates_the_state_immediately() {
    let core = started(2, 0);
    assert_eq!(current(&core), "1");
    assert_eq!(core.state.status, PlayerStatus::Loading);
    assert_eq!(
        (core.state.position_ms, core.state.duration_ms),
        (0, 180_000)
    );
}

#[test]
fn rapid_skips_move_one_by_one() {
    let mut core = started(10, 0);
    for _ in 0..5 {
        core.skip_next(false);
    }
    assert_eq!((core.state.current_index, current(&core)), (Some(5), "6"));
}

#[test]
fn repeat_one_applies_to_the_natural_end_only() {
    let mut core = started(2, 0);
    core.set_repeat(Repeat::One);
    core.skip_next(false);
    assert_eq!(current(&core), "2");
    core.skip_next(true);
    assert_eq!(current(&core), "2");
}

#[test]
fn repeat_all_loops_and_repeat_off_stops() {
    let mut core = started(2, 1);
    core.set_repeat(Repeat::All);
    core.skip_next(false);
    assert_eq!(current(&core), "1");

    let mut core = started(2, 1);
    assert_eq!(core.skip_next(false), Advance::Stop);
    assert_eq!(core.state.status, PlayerStatus::Idle);
    assert_eq!(core.state.current_index, None);
}

#[test]
fn previous_restarts_after_three_seconds() {
    let mut core = started(3, 1);
    assert!(!core.skip_previous(3500));
    assert_eq!(current(&core), "2");
    assert!(core.skip_previous(1000));
    assert_eq!(current(&core), "1");
}

#[test]
fn shuffle_touches_only_upcoming_tracks_and_restores_their_order() {
    let mut core = started(6, 1);
    core.set_shuffle(true);
    assert_eq!(core.state.current_index, Some(1));
    assert_eq!(ids(&core.state.queue[..2]), ["1", "2"]);
    let mut rest = upcoming(&core);
    rest.sort_unstable();
    assert_eq!(rest, [3, 4, 5, 6]);

    core.skip_next(false);
    let playing = current(&core).to_owned();
    core.set_shuffle(false);
    assert_eq!(current(&core), playing);
    assert!(upcoming(&core).is_sorted());
}

#[test]
fn play_shuffled_starts_at_the_seed_and_unshuffles_cleanly() {
    let mut core = Core::default();
    core.play_shuffled(tracks(6), Some("playlist:test".into()), None, Some(2));
    assert!(core.state.shuffle);
    assert_eq!((core.state.current_index, current(&core)), (Some(0), "3"));
    assert_eq!(core.state.queue.len(), 6);
    core.skip_next(false);
    let playing = current(&core).to_owned();
    core.set_shuffle(false);
    assert_eq!(current(&core), playing);
    assert!(upcoming(&core).is_sorted());
}

#[test]
fn picking_from_the_queue_does_not_reshuffle() {
    let mut core = started(6, 0);
    core.set_shuffle(true);
    let before = core.state.queue.clone();
    play(&mut core, &before, 3, None);
    assert_eq!(core.state.current_index, Some(3));
    assert_eq!(core.state.queue, before);
}

#[test]
fn errors_skip_even_under_repeat_one() {
    let mut core = started(3, 0);
    core.set_repeat(Repeat::One);
    let failure = core.fail(FailureKind::Unavailable).unwrap();
    assert!(failure.skip);
    core.skip_next(false);
    assert_eq!(current(&core), "2");
}

#[test]
fn many_errors_in_a_row_stop_playback() {
    let mut core = started(10, 0);
    let mut skipped = 0;
    while core.fail(FailureKind::Unavailable).is_some_and(|f| f.skip) {
        core.skip_next(false);
        skipped += 1;
    }
    assert_eq!(skipped, MAX_CONSECUTIVE_AUTO_SKIPS);
    assert_eq!(core.state.status, PlayerStatus::Idle);
    assert!(core.state.current_track().is_none());
}

#[test]
fn a_refusal_names_the_connection_and_stops_after_a_few_tracks() {
    let mut core = started(10, 0);
    let mut skipped = 0;
    loop {
        let failure = core.fail(FailureKind::Refused).unwrap();
        assert_eq!(failure.title_key, "player.youtube_refused_title");
        assert_eq!(
            failure.description_key,
            Some("player.youtube_refused_description")
        );
        if !failure.skip {
            break;
        }
        core.skip_next(false);
        skipped += 1;
    }
    assert_eq!(skipped, MAX_CONSECUTIVE_AUTO_SKIPS);
}

#[test]
fn offline_stops_at_once() {
    let mut core = started(3, 0);
    assert!(!core.fail(FailureKind::Offline).unwrap().skip);
    assert!(core.state.current_track().is_none());
}

#[test]
fn reorder_keeps_the_current_track() {
    let mut core = started(4, 1);
    core.reorder_queue(1, 3);
    assert_eq!(ids(&core.state.queue), ["1", "3", "4", "2"]);
    assert_eq!(core.state.current_index, Some(3));

    let mut core = started(4, 2);
    core.reorder_queue(0, 3);
    assert_eq!(ids(&core.state.queue), ["2", "3", "4", "1"]);
    assert_eq!(core.state.current_index, Some(1));
    core.reorder_queue(2, 0);
    assert_eq!(ids(&core.state.queue), ["4", "2", "3", "1"]);
    assert_eq!((core.state.current_index, current(&core)), (Some(2), "3"));
    core.reorder_queue(0, 10);
    core.reorder_queue(1, 1);
    assert_eq!(ids(&core.state.queue), ["4", "2", "3", "1"]);
}

#[test]
fn remove_and_insert_keep_the_playing_one() {
    let mut core = started(4, 2);
    assert!(core.remove_from_queue(3).is_some());
    let first = core.remove_from_queue(0).unwrap();
    assert_eq!(ids(&core.state.queue), ["2", "3"]);
    assert_eq!((core.state.current_index, current(&core)), (Some(1), "3"));
    assert!(core.remove_from_queue(1).is_none());
    assert!(core.remove_from_queue(5).is_none());
    core.insert_into_queue(0, first);
    assert_eq!(ids(&core.state.queue), ["1", "2", "3"]);
    assert_eq!(current(&core), "3");
}

#[test]
fn clear_queue_keeps_the_current_track() {
    let mut core = started(4, 2);
    core.clear_queue();
    assert_eq!(ids(&core.state.queue), ["3"]);
    assert_eq!(core.state.current_index, Some(0));
}

fn playlist(count: usize, at: usize) -> Core {
    let mut core = Core::default();
    play(&mut core, &tracks(count), at, Some("playlist:p1"));
    core
}

fn heard_to_the_end(core: &mut Core) -> Vec<String> {
    let mut heard = vec![current(core).to_owned()];
    loop {
        core.extension_due();
        if core.skip_next(false) != Advance::Load {
            return heard;
        }
        heard.push(current(core).to_owned());
    }
}

#[test]
fn playlist_shuffle_puts_the_playing_song_on_top_of_the_whole_playlist() {
    let mut core = playlist(10, 5);
    core.state.status = PlayerStatus::Playing;
    core.state.position_ms = 42_000;
    core.set_shuffle(true);
    assert_eq!((core.state.current_index, current(&core)), (Some(0), "6"));
    assert_eq!(
        ids(&core.state.queue)
            .into_iter()
            .collect::<HashSet<_>>()
            .len(),
        10
    );
    assert_eq!(
        (core.state.status, core.state.position_ms),
        (PlayerStatus::Playing, 42_000)
    );
}

#[test]
fn a_shuffled_playlist_plays_every_song_once() {
    let mut core = playlist(120, 60);
    core.set_shuffle(true);
    let heard = heard_to_the_end(&mut core);
    assert_eq!(heard.len(), 120);
    assert_eq!(heard.iter().collect::<HashSet<_>>().len(), 120);
}

#[test]
fn unshuffle_restores_the_playlist_order_and_keeps_play_next() {
    let mut core = playlist(10, 2);
    core.set_shuffle(true);
    core.skip_next(false);
    core.skip_next(false);
    let playing = current(&core).to_owned();
    core.set_shuffle(false);
    assert_eq!(ids(&core.state.queue), ids(&tracks(10)));
    assert_eq!(current(&core), playing);

    let mut core = playlist(6, 0);
    core.set_shuffle(true);
    core.play_next(track("x"));
    core.set_shuffle(false);
    assert_eq!(ids(&core.state.queue), ["1", "x", "2", "3", "4", "5", "6"]);
    assert_eq!(core.state.current_index, Some(0));
}

#[test]
fn unshuffle_keeps_removed_and_inserted_tracks() {
    let mut core = playlist(6, 0);
    core.set_shuffle(true);
    let four = core
        .state
        .queue
        .iter()
        .position(|track| track.id == "4")
        .unwrap();
    core.remove_from_queue(four);
    core.insert_into_queue(0, track("before"));
    core.set_shuffle(false);
    let queue = ids(&core.state.queue);
    assert!(!queue.contains(&"4".to_owned()));
    assert!(queue.contains(&"before".to_owned()));
    assert_eq!(current(&core), "1");
}

#[test]
fn starting_a_playlist_with_shuffle_on_puts_the_clicked_song_first() {
    let mut core = Core::default();
    core.state.shuffle = true;
    play(&mut core, &tracks(30), 12, Some("playlist:p1"));
    assert_eq!((core.state.current_index, current(&core)), (Some(0), "13"));
    assert_eq!(
        heard_to_the_end(&mut core)
            .into_iter()
            .collect::<HashSet<_>>()
            .len(),
        30
    );
}

#[test]
fn an_album_is_shuffled_after_the_current_song_only() {
    let mut core = Core::default();
    play(&mut core, &tracks(8), 3, Some("album:a1"));
    core.set_shuffle(true);
    assert_eq!(core.state.current_index, Some(3));
    assert_eq!(ids(&core.state.queue[..4]), ["1", "2", "3", "4"]);
}

#[test]
fn late_playlist_tracks_join_the_shuffle() {
    let all = tracks(250);
    let mut core = Core::default();
    play(&mut core, &all[..100], 10, Some("playlist:p1"));
    core.set_shuffle(true);
    core.sync_playlist_tracks("playlist:p1", &all);
    assert_eq!(
        heard_to_the_end(&mut core)
            .into_iter()
            .collect::<HashSet<_>>()
            .len(),
        250
    );
}

#[test]
fn a_big_playlist_is_not_put_in_the_queue_at_once() {
    let mut core = playlist(5000, 4000);
    core.set_shuffle(true);
    assert_eq!(current(&core), "4001");
    assert!(core.state.queue.len() <= 101);
    for _ in 0..150 {
        core.extension_due();
        core.skip_next(false);
    }
    assert!(core.state.queue.len() < 400);
    let playing = current(&core).to_owned();
    core.set_shuffle(false);
    assert_eq!(core.state.queue.len(), 5000);
    assert_eq!(current(&core), playing);
}

#[test]
fn a_station_turns_repeat_all_off_and_refills_with_one_track_left() {
    let mut core = Core::default();
    core.state.autoplay_similar = false;
    core.set_repeat(Repeat::All);
    core.start_station(vec![track("a")], "radio:a".into());
    assert_eq!(core.state.repeat, Repeat::Off);
    let request = core.extension().unwrap();
    assert_eq!(request.batch, 19);
    core.apply_extension(
        &request,
        vec![track("a"), track("b"), track("c")],
        not_hidden,
    );
    assert_eq!(ids(&core.state.queue), ["a", "b", "c"]);
    core.skip_next(false);
    assert!(core.extension_due());
    let request = core.extension().unwrap();
    assert_eq!(
        core.apply_extension(&request, vec![track("d"), track("b")], not_hidden),
        1
    );
}

#[test]
fn a_station_never_wraps_and_asks_for_more_at_its_end() {
    let mut core = Core::default();
    core.start_station(vec![track("a")], "radio:a".into());
    core.set_repeat(Repeat::All);
    assert_eq!(core.skip_next(true), Advance::FetchMore);
    let request = core.extension().unwrap();
    core.apply_extension(&request, vec![track("x")], not_hidden);
    assert_eq!(core.skip_next(true), Advance::Load);
    assert_eq!(current(&core), "x");
}

#[test]
fn removing_the_last_upcoming_track_asks_for_similar_ones() {
    let mut core = started(2, 0);
    assert!(!core.extension_due());
    core.remove_from_queue(1);
    assert!(core.extension_due());
    let request = core.extension().unwrap();
    core.apply_extension(&request, vec![track("s1"), track("s2")], not_hidden);
    assert_eq!(ids(&core.state.queue), ["1", "s1", "s2"]);
}

#[test]
fn repeat_all_loops_instead_of_adding_similar_tracks() {
    let mut core = started(2, 1);
    let request = core.extension().unwrap();
    core.set_repeat(Repeat::All);
    assert!(core.extension().is_none());
    assert_eq!(
        core.apply_extension(&request, vec![track("s1")], not_hidden),
        0
    );
    core.skip_next(true);
    assert_eq!(current(&core), "1");
}

fn unreleased(id: &str) -> Track {
    Track {
        unavailable: true,
        ..track(id)
    }
}

#[test]
fn unavailable_tracks_never_enter_the_queue() {
    let album = vec![
        unreleased("memo"),
        track("trendz"),
        unreleased("dc"),
        track("step"),
        unreleased("fomo"),
    ];
    let pick = |i: usize| without_unavailable(album.clone(), album[i].clone(), Some(i)).unwrap();
    let (queue, start, index) = pick(3);
    assert_eq!(ids(&queue), ["trendz", "step"]);
    assert_eq!((start.id.as_str(), index), ("step", Some(1)));
    assert_eq!(pick(0).1.id, "trendz");
    assert_eq!(pick(4).1.id, "trendz");
    assert!(without_unavailable(vec![unreleased("x")], unreleased("x"), None).is_none());
}

#[test]
fn hidden_tracks_ahead_are_dropped_from_a_station() {
    let mut core = Core::default();
    core.start_station(vec![track("a"), track("b"), track("c")], "radio:a".into());
    assert!(!core.drop_hidden(|t| t.id == "b"));
    assert_eq!(ids(&core.state.queue), ["a", "c"]);
    assert!(core.drop_hidden(|t| t.id == "a"));
}
