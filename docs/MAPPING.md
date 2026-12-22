# Таблица соответствия файлов

Собрана `scripts/mapping.py` по готовому коду. «~ папка» — файл растворён в модуле этой папки, точного соответствия скрипт не нашёл. «Не перенесён отдельным файлом» — код Electron, сервера Liner или Linux-композиторов, либо его работу делает сам GPUI; см. `PORTING.md`. 🔒 — нужен вход в аккаунт YouTube.

| Исходный файл | Файл в Rust/GPUI | InnerTube |
|---|---|---|
| `electron/auth-session-ipc.ts` | не перенесён отдельным файлом | — |
| `electron/auth-session-store.ts` | не перенесён отдельным файлом | — |
| `electron/channel.ts` | не перенесён отдельным файлом | — |
| `electron/compositor/commandPipe.ts` | не перенесён отдельным файлом | — |
| `electron/compositor/hyprland.ts` | не перенесён отдельным файлом | — |
| `electron/compositor/hyprlandBinds.ts` | не перенесён отдельным файлом | — |
| `electron/compositor/hyprlandIpc.ts` | не перенесён отдельным файлом | — |
| `electron/compositor/keys.ts` | `src/ui/text_input/keys.rs` | — |
| `electron/compositor/placement.ts` | не перенесён отдельным файлом | — |
| `electron/compositor/session.ts` | `src/features/settings/tabs/youtube/session.rs`<br>`src/player/session.rs` | — |
| `electron/compositor/sway.ts` | не перенесён отдельным файлом | — |
| `electron/cors.ts` | не перенесён отдельным файлом | — |
| `electron/cover-fetch.ts` | не перенесён отдельным файлом | — |
| `electron/deeplink.ts` | не перенесён отдельным файлом | — |
| `electron/discord.ts` | `src/features/discord/activity.rs`<br>`src/features/discord/mod.rs` | — |
| `electron/edge-headers.ts` | не перенесён отдельным файлом | — |
| `electron/ipc-guard.ts` | не перенесён отдельным файлом | — |
| `electron/local-tracks/importer.ts` | не перенесён отдельным файлом | — |
| `electron/local-tracks/ipc.ts` | `src/features/discord/ipc.rs` | — |
| `electron/local-tracks/library.ts` | `src/features/library/mod.rs`<br>`src/shell/sidebar/library.rs`<br>`src/state/library.rs` | — |
| `electron/local-tracks/metadata.ts` | не перенесён отдельным файлом | — |
| `electron/local-tracks/protocol.ts` | не перенесён отдельным файлом | — |
| `electron/local-tracks/types.ts` | `src/models.rs`<br>`src/state/shortcuts_store.rs` | — |
| `electron/main.ts` | `src/app.rs` | — |
| `electron/mediaShortcuts.ts` | `src/features/shortcuts/mod.rs` | — |
| `electron/netdiag.ts` | не перенесён отдельным файлом | — |
| `electron/netprobe/ipc.ts` | `src/features/discord/ipc.rs` | — |
| `electron/netprobe/outcome.ts` | не перенесён отдельным файлом | — |
| `electron/netprobe/types.ts` | `src/models.rs`<br>`src/state/shortcuts_store.rs` | — |
| `electron/overlay.ts` | `src/features/overlay/mod.rs`<br>`src/features/overlay/presence.rs` | — |
| `electron/preload.ts` | не перенесён отдельным файлом | — |
| `electron/saved-tracks/ipc.ts` | `src/features/discord/ipc.rs` | — |
| `electron/saved-tracks/library.ts` | `src/features/library/mod.rs`<br>`src/shell/sidebar/library.rs`<br>`src/state/library.rs` | — |
| `electron/saved-tracks/types.ts` | `src/models.rs`<br>`src/state/shortcuts_store.rs` | — |
| `electron/shutdown.ts` | не перенесён отдельным файлом | — |
| `electron/sleep-blocker.ts` | не перенесён отдельным файлом | — |
| `electron/storage-location.ts` | не перенесён отдельным файлом | — |
| `electron/thumbar.ts` | не перенесён отдельным файлом | — |
| `electron/touchbar.ts` | не перенесён отдельным файлом | — |
| `electron/window-drag.ts` | не перенесён отдельным файлом | — |
| `electron/window-state.ts` | `src/window_state.rs` | — |
| `electron/youtube/botguard.ts` | не перенесён отдельным файлом | — |
| `electron/youtube/n-factory.ts` | не перенесён отдельным файлом | — |
| `electron/youtube/n-solver.ts` | не перенесён отдельным файлом | — |
| `electron/youtube/player-eval.ts` | не перенесён отдельным файлом | — |
| `electron/youtube/potoken-preload.ts` | не перенесён отдельным файлом | — |
| `electron/youtube/potoken.ts` | не перенесён отдельным файлом | — |
| `electron/youtube/request-origin.ts` | не перенесён отдельным файлом | — |
| `electron/youtube/tv-session.ts` | не перенесён отдельным файлом | — |
| `electron/youtube/web-minter.ts` | не перенесён отдельным файлом | — |
| `electron/youtube/worker-ipc.ts` | не перенесён отдельным файлом | — |
| `electron/zoom.ts` | не перенесён отдельным файлом | — |
| `packages/soundcloud/src/abort.ts` | не перенесён отдельным файлом | — |
| `packages/soundcloud/src/api.ts` | не перенесён отдельным файлом | — |
| `packages/soundcloud/src/catalog.ts` | `src/innertube/catalog/catalog.rs` | — |
| `packages/soundcloud/src/clientId.ts` | не перенесён отдельным файлом | — |
| `packages/soundcloud/src/ids.ts` | не перенесён отдельным файлом | — |
| `packages/soundcloud/src/json.ts` | `src/innertube/json.rs` | — |
| `packages/soundcloud/src/mappers.ts` | `src/innertube/mappers/mod.rs` | — |
| `packages/soundcloud/src/request.ts` | не перенесён отдельным файлом | — |
| `packages/soundcloud/src/resolveUrl.ts` | не перенесён отдельным файлом | — |
| `packages/soundcloud/src/search.ts` | `src/innertube/catalog/search.rs`<br>`src/innertube/mappers/search.rs` | — |
| `packages/soundcloud/src/signedUrlExpiry.ts` | не перенесён отдельным файлом | — |
| `packages/soundcloud/src/stream.ts` | `src/player/stream.rs` | — |
| `packages/soundcloud/src/stubs.ts` | не перенесён отдельным файлом | — |
| `packages/soundcloud/src/track.ts` | `src/innertube/mappers/track.rs`<br>`src/models.rs` | — |
| `packages/soundcloud/src/transcodings.ts` | не перенесён отдельным файлом | — |
| `packages/soundcloud/src/types.ts` | `src/models.rs`<br>`src/state/shortcuts_store.rs` | — |
| `packages/ytmusic/src/abort.ts` | не перенесён отдельным файлом | все (транспорт и парсинг) |
| `packages/ytmusic/src/catalog/catalog.ts` | `src/innertube/catalog/catalog.rs` | browse, next, music/get_queue |
| `packages/ytmusic/src/catalog/channelUploads.ts` | `src/innertube/catalog/channel_uploads.rs` | browse, next, music/get_queue |
| `packages/ytmusic/src/catalog/collections.ts` | `src/innertube/catalog/collections.rs` | browse, next, music/get_queue |
| `packages/ytmusic/src/catalog/continuation.ts` | `src/innertube/catalog/continuation.rs` | browse, next, music/get_queue |
| `packages/ytmusic/src/catalog/ranking.ts` | `src/innertube/catalog/ranking.rs` | browse, next, music/get_queue |
| `packages/ytmusic/src/catalog/search.ts` | `src/innertube/catalog/search.rs` | search |
| `packages/ytmusic/src/client.ts` | `src/innertube/client.rs`<br>`src/innertube/profiles.rs` | все (транспорт и парсинг) |
| `packages/ytmusic/src/json.ts` | `src/innertube/json.rs` | все (транспорт и парсинг) |
| `packages/ytmusic/src/mappers/artist.ts` | `src/innertube/mappers/artist.rs` | все (транспорт и парсинг) |
| `packages/ytmusic/src/mappers/audioVariant.ts` | `src/innertube/mappers/audio_variant.rs` | все (транспорт и парсинг) |
| `packages/ytmusic/src/mappers/card.ts` | `src/innertube/mappers/card.rs` | все (транспорт и парсинг) |
| `packages/ytmusic/src/mappers/collection.ts` | `src/innertube/mappers/collection.rs` | все (транспорт и парсинг) |
| `packages/ytmusic/src/mappers/monthlyListeners.ts` | `src/innertube/mappers/monthly_listeners.rs` | все (транспорт и парсинг) |
| `packages/ytmusic/src/mappers/plays.ts` | `src/innertube/mappers/plays.rs` | все (транспорт и парсинг) |
| `packages/ytmusic/src/mappers/queue.ts` | `src/innertube/mappers/queue.rs` | все (транспорт и парсинг) |
| `packages/ytmusic/src/mappers/search.ts` | `src/innertube/mappers/search.rs` | все (транспорт и парсинг) |
| `packages/ytmusic/src/mappers/text.ts` | `src/innertube/mappers/text.rs` | все (транспорт и парсинг) |
| `packages/ytmusic/src/mappers/thumbnail.ts` | `src/innertube/mappers/thumbnail.rs` | все (транспорт и парсинг) |
| `packages/ytmusic/src/mappers/track.ts` | `src/innertube/mappers/track.rs` | все (транспорт и парсинг) |
| `packages/ytmusic/src/types.ts` | `src/models.rs`<br>`src/state/shortcuts_store.rs` | все (транспорт и парсинг) |
| `packages/ytmusic/src/visitorData.ts` | `src/innertube/visitor_data.rs` | все (транспорт и парсинг) |
| `src/app/App.tsx` | `src/app.rs` | — |
| `src/app/DeeplinkHandler.tsx` | не перенесён отдельным файлом | — |
| `src/app/EnvironmentWarning.tsx` | не перенесён отдельным файлом | — |
| `src/app/KeepAlivePage.tsx` | `src/shell/outlet.rs` | — |
| `src/app/OverlayApp.tsx` | не перенесён отдельным файлом | — |
| `src/app/globals.css` | `src/theme.rs`<br>`src/ui/skeleton.rs` | — |
| `src/app/mainWindowServices.ts` | не перенесён отдельным файлом | — |
| `src/app/routes.tsx` | `src/router.rs`<br>`src/shell/outlet.rs` | — |
| `src/entities/badge/model/badgeAlign.ts` | не перенесён отдельным файлом | — |
| `src/entities/badge/model/badgeKinds.ts` | не перенесён отдельным файлом | — |
| `src/entities/badge/ui/LinerBadge.tsx` | `src/ui/badge.rs` | — |
| `src/entities/badge/ui/badges.css` | `src/ui/badge.rs` | — |
| `src/entities/user/lib/userDisplayName.ts` | `src/ui/user_avatar.rs` | — |
| `src/entities/user/model/types.ts` | `src/models.rs`<br>`src/state/shortcuts_store.rs` | — |
| `src/entities/user/ui/UserAvatar.tsx` | `src/ui/user_avatar.rs` | — |
| `src/features/artist/hooks/useArtist.ts` | `src/features/artist/page.rs` | browse UC… |
| `src/features/artist/hooks/useArtistAvatar.ts` | ~ `src/features/artist/` | browse UC… |
| `src/features/artist/lib/artistAvatar.ts` | `src/features/artist/avatar.rs` | browse UC… |
| `src/features/artist/lib/artistResolver.ts` | `src/features/artist/resolver.rs` | browse UC… |
| `src/features/artist/ui/ArtistAboutText.tsx` | `src/features/artist/about.rs` | browse UC… |
| `src/features/artist/ui/ArtistAvatar.tsx` | `src/features/artist/avatar.rs` | browse UC… |
| `src/features/artist/ui/ArtistBanner.tsx` | `src/features/artist/banner.rs` | browse UC… |
| `src/features/artist/ui/ArtistLink.tsx` | `src/features/artist/artist_link.rs` | browse UC… |
| `src/features/artist/ui/ArtistPage.tsx` | `src/features/artist/page.rs` | browse UC… |
| `src/features/artist/ui/ArtistPageSkeleton.tsx` | `src/features/artist/skeleton.rs` | browse UC… |
| `src/features/artist/ui/ArtistProfileModal.tsx` | `src/features/artist/profile_modal.rs` | browse UC… |
| `src/features/artist/ui/LatestReleaseCard.tsx` | `src/features/artist/latest_release.rs` | browse UC… |
| `src/features/auth/hooks/useProfile.ts` | `src/features/profile/mod.rs` | — (вход через YouTube-аккаунт) |
| `src/features/auth/hooks/useProviderSignIn.ts` | ~ `src/features/auth/` | — (вход через YouTube-аккаунт) |
| `src/features/auth/hooks/useUsernameAvailability.ts` | ~ `src/features/auth/` | — (вход через YouTube-аккаунт) |
| `src/features/auth/lib/passwordReset.ts` | ~ `src/features/auth/` | — (вход через YouTube-аккаунт) |
| `src/features/auth/store/authStore.ts` | ~ `src/features/auth/` | — (вход через YouTube-аккаунт) |
| `src/features/auth/ui/AuthLock.tsx` | ~ `src/ui/` | — (вход через YouTube-аккаунт) |
| `src/features/auth/ui/DitheredLinerArt.tsx` | `src/features/auth/dithered_liner_art.rs` | — (вход через YouTube-аккаунт) |
| `src/features/auth/ui/LinkAccountDialog.tsx` | ~ `src/ui/` | — (вход через YouTube-аккаунт) |
| `src/features/auth/ui/LoginBrandPanel.tsx` | `src/features/auth/login_brand_panel.rs` | — (вход через YouTube-аккаунт) |
| `src/features/auth/ui/LoginPage.tsx` | `src/features/auth/login_page.rs` | — (вход через YouTube-аккаунт) |
| `src/features/auth/ui/ProviderSignInButtons.tsx` | ~ `src/ui/` | — (вход через YouTube-аккаунт) |
| `src/features/auth/ui/SignOutDialog.tsx` | ~ `src/ui/` | — (вход через YouTube-аккаунт) |
| `src/features/auth/ui/SignUpEmailDialog.tsx` | ~ `src/ui/` | — (вход через YouTube-аккаунт) |
| `src/features/collection/hooks/useCollection.ts` | `src/features/collection/cache.rs` | browse MPREb_/VL… |
| `src/features/collection/lib/collectionPreview.ts` | ~ `src/features/collection/` | browse MPREb_/VL… |
| `src/features/collection/lib/openRelease.ts` | `src/features/collection/open_release.rs` | browse MPREb_/VL… |
| `src/features/collection/ui/AlbumCard.tsx` | `src/features/collection/album_card.rs` | browse MPREb_/VL… |
| `src/features/collection/ui/CollectionPage.tsx` | `src/features/collection/page.rs` | browse MPREb_/VL… |
| `src/features/collection/ui/CollectionPageSkeleton.tsx` | `src/features/collection/skeleton.rs` | browse MPREb_/VL… |
| `src/features/collection/ui/ReleaseCard.tsx` | `src/features/collection/album_card.rs`<br>`src/features/collection/release_card.rs` | browse MPREb_/VL… |
| `src/features/connectivity/engine/connectionController.ts` | `src/features/connectivity/banner.rs` | — |
| `src/features/connectivity/lib/classify.ts` | ~ `src/features/connectivity/` | — |
| `src/features/connectivity/lib/diagnostics.ts` | ~ `src/features/connectivity/` | — |
| `src/features/connectivity/lib/failureKind.ts` | ~ `src/features/connectivity/` | — |
| `src/features/connectivity/lib/probe.ts` | ~ `src/features/connectivity/` | — |
| `src/features/connectivity/store/connectionStatusStore.ts` | ~ `src/features/connectivity/` | — |
| `src/features/connectivity/store/connectivityStore.ts` | `src/state/connectivity_store.rs` | — |
| `src/features/connectivity/ui/ConnectionIssueModal.tsx` | `src/features/connectivity/banner.rs` | — |
| `src/features/connectivity/ui/SidebarStatusBadge.tsx` | `src/features/connectivity/sidebar_status_badge.rs` | — |
| `src/features/connectivity/ui/issueLook.ts` | `src/features/connectivity/sidebar_status_badge.rs` | — |
| `src/features/covers/lib/coverArt.ts` | `src/ui/cover_image.rs` | — |
| `src/features/covers/lib/coverLocal.ts` | ~ `src/features/` | — |
| `src/features/covers/ui/AppImage.tsx` | ~ `src/ui/` | — |
| `src/features/covers/ui/CoverImage.tsx` | `src/ui/cover_image.rs` | — |
| `src/features/covers/ui/CoverSwRegistrar.tsx` | ~ `src/ui/` | — |
| `src/features/discord/contracts.ts` | ~ `src/features/discord/` | — |
| `src/features/discord/hooks/useDiscordConnection.ts` | ~ `src/features/discord/` | — |
| `src/features/discord/hooks/useDiscordLinkWarmup.ts` | ~ `src/features/discord/` | — |
| `src/features/discord/hooks/useDiscordStatus.ts` | ~ `src/features/discord/` | — |
| `src/features/discord/hooks/useDiscordSync.ts` | `src/features/discord/mod.rs` | — |
| `src/features/discord/hooks/useMyBadges.ts` | ~ `src/features/discord/` | — |
| `src/features/discord/store/discordLinkStore.ts` | `src/state/discord_link_store.rs` | — |
| `src/features/discord/store/discordSettingsStore.ts` | `src/state/discord_settings_store.rs` | — |
| `src/features/discord/ui/DiscordAccountCard.tsx` | `src/features/settings/tabs/discord/card.rs` | — |
| `src/features/friends/hooks/useEdgeFade.ts` | ~ `src/features/friends/` | — (нет аналога) |
| `src/features/friends/lib/format.ts` | `src/features/settings/tabs/storage/format.rs` | — (нет аналога) |
| `src/features/friends/lib/motion.ts` | ~ `src/features/friends/` | — (нет аналога) |
| `src/features/friends/model/api.ts` | ~ `src/features/friends/` | — (нет аналога) |
| `src/features/friends/model/types.ts` | `src/models.rs`<br>`src/state/shortcuts_store.rs` | — (нет аналога) |
| `src/features/friends/store/friendsStore.ts` | `src/state/friends_store.rs` | — (нет аналога) |
| `src/features/friends/store/useFriendsStore.ts` | `src/state/friends_store.rs` | — (нет аналога) |
| `src/features/friends/ui/FriendsModal.tsx` | `src/features/friends/modal.rs` | — (нет аналога) |
| `src/features/friends/ui/FriendsModalShell.tsx` | `src/features/friends/parts.rs` | — (нет аналога) |
| `src/features/friends/ui/FriendsTabs.tsx` | `src/features/friends/modal.rs` | — (нет аналога) |
| `src/features/friends/ui/PersonList.tsx` | `src/features/friends/parts.rs` | — (нет аналога) |
| `src/features/friends/ui/PersonRows.tsx` | `src/features/friends/parts.rs` | — (нет аналога) |
| `src/features/friends/ui/RequestsPane.tsx` | `src/features/friends/modal.rs` | — (нет аналога) |
| `src/features/friends/ui/VisitorFriendsModal.tsx` | ~ `src/ui/` | — (нет аналога) |
| `src/features/home/hooks/sessionAwareLoad.ts` | ~ `src/features/home/` | browse FEmusic_home, next RDAMVM |
| `src/features/home/hooks/useCoverFluidColors.ts` | ~ `src/features/home/` | browse FEmusic_home, next RDAMVM |
| `src/features/home/hooks/useDailyMixActions.tsx` | `src/features/home/daily_mixes_section.rs` | browse FEmusic_home, next RDAMVM |
| `src/features/home/hooks/useDailyMixes.ts` | `src/features/home/daily_mixes.rs` | browse FEmusic_home, next RDAMVM |
| `src/features/home/hooks/useExploreCollections.ts` | ~ `src/features/home/` | browse FEmusic_home, next RDAMVM |
| `src/features/home/hooks/useHomeBackdrop.ts` | ~ `src/features/home/` | browse FEmusic_home, next RDAMVM |
| `src/features/home/hooks/useListeningNow.ts` | ~ `src/features/home/` | browse FEmusic_home, next RDAMVM |
| `src/features/home/hooks/usePopularTracks.ts` | ~ `src/features/home/` | browse FEmusic_home, next RDAMVM |
| `src/features/home/hooks/useRecentlyPlayed.ts` | ~ `src/features/home/` | browse FEmusic_home, next RDAMVM |
| `src/features/home/lib/colorAnalysis.ts` | `src/features/home/fluid_colors.rs` | browse FEmusic_home, next RDAMVM |
| `src/features/home/lib/extractFluidColors.ts` | `src/features/home/fluid_colors.rs` | browse FEmusic_home, next RDAMVM |
| `src/features/home/lib/lightFluidColors.ts` | ~ `src/features/home/` | browse FEmusic_home, next RDAMVM |
| `src/features/home/store/wavePrefsStore.ts` | `src/state/wave_prefs_store.rs` | browse FEmusic_home, next RDAMVM |
| `src/features/home/ui/DailyMixCard.tsx` | `src/features/home/daily_mixes_section.rs` | browse FEmusic_home, next RDAMVM |
| `src/features/home/ui/DailyMixCover.tsx` | `src/features/home/daily_mix_cover.rs` | browse FEmusic_home, next RDAMVM |
| `src/features/home/ui/DailyMixesSection.tsx` | `src/features/home/daily_mixes_section.rs`<br>`src/features/home/section_heading.rs` | browse FEmusic_home, next RDAMVM |
| `src/features/home/ui/HomePage.tsx` | `src/features/home/page.rs` | browse FEmusic_home, next RDAMVM |
| `src/features/home/ui/HomePageSkeleton.tsx` | `src/features/home/home_page_skeleton.rs` | browse FEmusic_home, next RDAMVM |
| `src/features/home/ui/IconSwap.tsx` | ~ `src/ui/` | browse FEmusic_home, next RDAMVM |
| `src/features/home/ui/ListeningNowSection.tsx` | ~ `src/ui/` | browse FEmusic_home, next RDAMVM |
| `src/features/home/ui/MyWaveHero.tsx` | `src/features/home/my_wave_hero.rs` | browse FEmusic_home, next RDAMVM |
| `src/features/home/ui/PopularTracksSection.tsx` | `src/features/home/popular_tracks_section.rs` | browse FEmusic_charts |
| `src/features/home/ui/SectionHeading.tsx` | `src/features/home/section_heading.rs` | browse FEmusic_home, next RDAMVM |
| `src/features/home/ui/WaveGlyph.tsx` | `src/features/home/wave_glyph.rs` | browse FEmusic_home, next RDAMVM |
| `src/features/home/ui/WaveSettingsModal.tsx` | `src/features/home/wave_settings_modal.rs` | browse FEmusic_home, next RDAMVM |
| `src/features/human-check/store/humanCheckStore.ts` | ~ `src/features/` | — |
| `src/features/human-check/ui/CheckFrame.tsx` | ~ `src/ui/` | — |
| `src/features/human-check/ui/HumanCheckNotice.tsx` | ~ `src/ui/` | — |
| `src/features/human-check/ui/ShieldBadge.tsx` | ~ `src/ui/` | — |
| `src/features/library/cached/hooks/useIsTrackCached.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/cached/store/cachedTracksStore.ts` | `src/state/cached_tracks_store.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/cached/ui/CachedSongsCard.tsx` | `src/features/library/cached/page.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/cached/ui/CachedSongsCover.tsx` | ~ `src/ui/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/cached/ui/CachedTrackList.tsx` | `src/features/library/cached/page.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/cached/ui/CachedTracksPage.tsx` | `src/features/library/cached/page.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/hooks/useCopyPlaylist.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/hooks/useExternalItems.ts` | `src/features/library/page/items.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/hooks/useIsTrackLiked.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/hooks/useLibraryMutations.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/hooks/useLikedTracks.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/hooks/useLikesCover.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/hooks/usePlaylistCover.tsx` | `src/features/library/playlist_page/edit.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/hooks/usePlaylistVisibility.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/hooks/usePlaylists.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/hooks/useYoutubeLibraryItems.ts` | `src/features/library/page/items.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/lib/likesCoverPalette.ts` | `src/ui/cover_collage.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/lib/offlineMix.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/lib/playlistCover.ts` | `src/util/cover.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/local/hooks/useAudioFileDrop.ts` | `src/features/library/local/drop_zone.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/local/hooks/useLocalImport.ts` | `src/shell/toasts.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/local/hooks/useLocalTracks.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/local/lib/formatLocalDurations.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/local/store/localLibraryStore.ts` | `src/state/local_library_store.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/local/ui/LocalDropStack.tsx` | `src/features/library/local/drop_zone.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/local/ui/LocalDropZone.tsx` | `src/features/library/local/drop_zone.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/local/ui/LocalFilesCard.tsx` | `src/features/library/page/cards.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/local/ui/LocalFilesCover.tsx` | ~ `src/ui/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/local/ui/LocalFilesIcon.tsx` | ~ `src/ui/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/local/ui/LocalTrackList.tsx` | `src/features/library/local/page.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/local/ui/LocalTracksEmpty.tsx` | `src/features/library/local/page.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/local/ui/LocalTracksHero.tsx` | `src/features/library/local/page.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/local/ui/LocalTracksPage.tsx` | `src/features/library/local/page.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/local/ui/RemoveAllLocalDialog.tsx` | `src/features/library/local/page.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/saved/engine/savedTrackFetcher.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/saved/engine/savedTrackSync.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/saved/engine/signOutChoice.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/saved/hooks/useSavedTracks.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/saved/store/savedTracksStore.ts` | `src/state/saved_tracks_store.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/saved/ui/SavedLikesPage.tsx` | `src/features/library/saved/page.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/detectImportSource.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/importTypes.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/manager/clientImportManager.ts` | ~ `src/features/library/` | search |
| `src/features/library/services/import/manager/finalizeImport.ts` | ~ `src/features/library/` | search |
| `src/features/library/services/import/manager/localImportJobs.ts` | ~ `src/features/library/` | search |
| `src/features/library/services/import/parseImportSource.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/shared/http.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/shared/titles.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/shared/url.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/sources/appleMusic/appleMusicSource.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/sources/appleMusic/appleMusicToken.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/sources/appleMusic/appleMusicTracks.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/sources/appleMusic/appleMusicUrl.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/sources/deezerSource.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/sources/soundcloud/soundcloudCollection.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/sources/soundcloud/soundcloudHydration.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/sources/soundcloud/soundcloudLikes.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/sources/soundcloud/soundcloudResolve.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/sources/soundcloud/soundcloudSource.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/sources/soundcloud/soundcloudTracks.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/sources/soundcloud/soundcloudUrl.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/sources/spotify/spotifyAuth.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/sources/spotify/spotifyEmbed.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/sources/spotify/spotifyPathfinder.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/sources/spotify/spotifySecret.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/sources/spotify/spotifySource.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/sources/spotify/spotifyTotp.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/sources/spotify/spotifyUrl.ts` | ~ `src/features/library/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/services/import/sources/youtube/youtubeSingleVideo.ts` | ~ `src/features/library/` | browse VL… + continuation |
| `src/features/library/services/import/sources/youtube/youtubeSource.ts` | ~ `src/features/library/` | browse VL… + continuation |
| `src/features/library/store/importPendingTrack.ts` | `src/shell/toasts.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/store/importStore.ts` | `src/state/import_store.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/store/modalStore.ts` | `src/state/modal_store.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/store/sidebarPrefsStore.ts` | `src/state/sidebar_prefs_store.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/ui/ImportingPlaylistCard.tsx` | `src/features/library/page/importing.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/ui/LibraryControls.tsx` | ~ `src/ui/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/ui/LibraryGrid.tsx` | `src/features/library/page/cards.rs`<br>`src/features/library/page/empty.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/ui/LibraryPage.tsx` | `src/features/library/page.rs`<br>`src/features/library/page/items.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/ui/LibraryTabs.tsx` | ~ `src/ui/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/ui/PlaylistByline.tsx` | ~ `src/ui/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/ui/PlaylistCard.tsx` | `src/features/library/page/cards.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/ui/PlaylistPage.tsx` | `src/features/library/playlist_page.rs` | browse VL… + continuation; локальные плейлисты |
| `src/features/library/ui/PlaylistPageSkeleton.tsx` | ~ `src/ui/` | browse VL… + continuation; локальные плейлисты |
| `src/features/library/ui/SidebarVisibilityMenu.tsx` | ~ `src/ui/` | music/get_queue (метаданные); хранение локально |
| `src/features/library/ui/SourceBadge.tsx` | `src/ui/source_badge.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/ui/TrackSearch.tsx` | `src/features/library/search_field.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/ui/TrackSort.tsx` | `src/features/library/local/search.rs`<br>`src/features/library/playlist_page/tracks.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/ui/modals/AddToLibraryModal.tsx` | `src/features/library/modals/confirm.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/ui/modals/AddToPlaylistModal.tsx` | `src/features/library/modals/add_to_playlist.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/ui/modals/CreatePlaylistModal.tsx` | `src/features/library/modals/create_playlist.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/ui/modals/ImportLikesModal.tsx` | `src/features/library/modals/import_likes.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/ui/modals/ImportReviewModal.tsx` | `src/features/library/modals/import_review.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/ui/modals/RemoveFromLibraryModal.tsx` | `src/features/library/modals/confirm.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/library/ui/modals/RemoveFromPlaylistModal.tsx` | `src/features/library/modals/confirm.rs` | music/get_queue (метаданные); хранение локально |
| `src/features/lyrics/canvas/buildLines.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/drawInstrumental.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/drawLine.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/drawScene.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/drawWord.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/easing.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/edgeFog.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/exitClock.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/fonts.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/frameLoop.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/instrumentalNote.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/instrumentalTiming.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/layoutBlock.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/layoutLines.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/lineBitmaps.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/liveLayer.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/lyricsCanvasRenderer.ts` | `src/features/lyrics/canvas_view.rs` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/lyricsScene.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/sceneLines.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/scrollFollow.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/scrollMotion.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/scrollPlan.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/textMeasure.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/timing.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/tokens.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/types.ts` | `src/models.rs`<br>`src/state/shortcuts_store.rs` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/canvas/wrapRuns.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/engine/lyricsChanges.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/engine/lyricsParser.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/hooks/useLyricsAnimator.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/store/lyricsCache.ts` | ~ `src/features/lyrics/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/store/lyricsLibrary.ts` | `src/state/lyrics_library.rs` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/store/lyricsStore.ts` | `src/features/lyrics/store.rs` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/ui/LyricsNotchControls.tsx` | `src/features/lyrics/notch_controls.rs` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/ui/LyricsProviderIsland.tsx` | `src/features/lyrics/notch_controls.rs` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/ui/LyricsReportMenu.tsx` | ~ `src/ui/` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/lyrics/ui/ReportLyricsDialog.tsx` | `src/features/lyrics/report_dialog.rs` | next → browse MPLYt… (ANDROID_MUSIC: с таймингами) |
| `src/features/navigation/data/navigation.ts` | ~ `src/features/` | — |
| `src/features/navigation/fullscreenRouteContext.ts` | ~ `src/features/` | — |
| `src/features/navigation/hooks/useActiveBackgroundCover.ts` | ~ `src/features/` | — |
| `src/features/navigation/hooks/useDisableButtonFocus.ts` | ~ `src/features/` | — |
| `src/features/navigation/hooks/useGlobalShortcuts.ts` | `src/features/shortcuts/mod.rs` | — |
| `src/features/navigation/hooks/useWindowPresence.ts` | ~ `src/features/` | — |
| `src/features/navigation/hooks/useWindowState.ts` | `src/window_state.rs` | — |
| `src/features/navigation/ui/AppFrame.tsx` | `src/features/player/fullscreen.rs`<br>`src/features/search/panel.rs` | — |
| `src/features/navigation/ui/DynamicBlurBackground.tsx` | `src/shell/backdrop.rs` | — |
| `src/features/navigation/ui/Header.tsx` | `src/features/profile/header.rs` | — |
| `src/features/navigation/ui/PageCoverBackdrop.tsx` | `src/shell/backdrop.rs` | — |
| `src/features/navigation/ui/QueueRoomCard.tsx` | ~ `src/ui/` | — |
| `src/features/navigation/ui/RightDrawer.tsx` | `src/shell/right_drawer.rs`<br>`src/shell/right_drawer/queue.rs` | — |
| `src/features/navigation/ui/RightDrawerHeader.tsx` | `src/shell/right_drawer/header.rs` | — |
| `src/features/navigation/ui/RoomControlMorphIcon.tsx` | ~ `src/ui/` | — |
| `src/features/navigation/ui/RoomMembersModal.tsx` | ~ `src/ui/` | — |
| `src/features/navigation/ui/Sidebar.tsx` | `src/features/settings/sidebar.rs` | — |
| `src/features/navigation/ui/WindowControlIcons.tsx` | `src/shell/window_controls.rs` | — |
| `src/features/navigation/ui/WindowControls.tsx` | `src/shell/window_controls.rs` | — |
| `src/features/navigation/ui/WindowControlsNotch.tsx` | `src/shell/window_controls.rs` | — |
| `src/features/navigation/utils/shortcutGuards.ts` | `src/features/shortcuts/mod.rs` | — |
| `src/features/notifications/store/notificationsStore.ts` | `src/state/notifications_store.rs` | — |
| `src/features/notifications/ui/NotificationToastBridge.tsx` | `src/features/notifications/popover.rs` | — |
| `src/features/overlay/contracts.ts` | ~ `src/features/overlay/` | — |
| `src/features/overlay/hooks/useOverlaySync.ts` | `src/features/overlay/mod.rs` | — |
| `src/features/overlay/lib/overlayLyrics.ts` | `src/features/overlay/overlay_lyrics.rs` | — |
| `src/features/overlay/lib/shortcutUtils.ts` | `src/state/shortcut_matching.rs` | — |
| `src/features/overlay/store/overlaySettingsStore.ts` | `src/state/overlay_settings_store.rs` | — |
| `src/features/overlay/ui/OverlayLyricsTray.tsx` | `src/features/overlay/lyrics_tray.rs` | — |
| `src/features/overlay/ui/OverlayPlayer.tsx` | `src/features/overlay/overlay_player.rs` | — |
| `src/features/overlay/ui/PixelMascot.tsx` | `src/features/overlay/pixel_mascot.rs`<br>`src/features/settings/tabs/overlay/mascot.rs` | — |
| `src/features/player/engine/accountPlayback.ts` | ~ `src/features/player/` | player, next RDAMVM |
| `src/features/player/engine/audioOutput.ts` | `src/player/audio/output.rs` | player, next RDAMVM |
| `src/features/player/engine/doubleClickTrack.ts` | ~ `src/features/player/` | player, next RDAMVM |
| `src/features/player/engine/equalizer.ts` | `src/player/equalizer.rs` | player, next RDAMVM |
| `src/features/player/engine/exactSongVersion.ts` | ~ `src/features/player/` | player, next RDAMVM |
| `src/features/player/engine/kawarpEngine.ts` | ~ `src/features/player/` | player, next RDAMVM |
| `src/features/player/engine/lyricsChangeSync.ts` | ~ `src/features/player/` | player, next RDAMVM |
| `src/features/player/engine/nowPlayingLog.ts` | ~ `src/features/player/` | player, next RDAMVM |
| `src/features/player/engine/pitchShifter.ts` | ~ `src/features/player/` | player, next RDAMVM |
| `src/features/player/engine/playbackStream.ts` | ~ `src/features/player/` | player, next RDAMVM |
| `src/features/player/engine/playerEngine.ts` | `src/features/lyrics/store.rs`<br>`src/player/commands.rs`<br>`src/player/queue.rs` | player, next RDAMVM |
| `src/features/player/engine/playerRuntime.ts` | `src/player/player.rs` | player, next RDAMVM |
| `src/features/player/engine/playlistShuffle.ts` | `src/player/shuffle.rs` | player, next RDAMVM |
| `src/features/player/engine/radioMode.ts` | `src/player/radio.rs` | player, next RDAMVM |
| `src/features/player/engine/streamResolver.ts` | ~ `src/features/player/` | player, next RDAMVM |
| `src/features/player/engine/trackAudioOverrides.ts` | `src/player/overrides.rs` | player, next RDAMVM |
| `src/features/player/engine/volume.ts` | `src/features/player/fullscreen/column.rs` | player, next RDAMVM |
| `src/features/player/engine/youtubeStandIn.ts` | ~ `src/features/player/` | player, next RDAMVM |
| `src/features/player/hooks/mediaClock.ts` | ~ `src/features/player/` | — |
| `src/features/player/hooks/pixelSnap.ts` | ~ `src/features/player/` | — |
| `src/features/player/hooks/useAppIconSync.ts` | ~ `src/features/player/` | — |
| `src/features/player/hooks/useLyricsCanvas.ts` | `src/features/lyrics/canvas_view.rs` | — |
| `src/features/player/hooks/usePlayerState.ts` | ~ `src/features/player/` | — |
| `src/features/player/hooks/useSettledLyricsLayout.ts` | ~ `src/features/player/` | — |
| `src/features/player/hooks/useSongMenuItems.tsx` | `src/features/player/song_menu.rs` | — |
| `src/features/player/lib/fullscreenScale.ts` | ~ `src/features/player/` | — |
| `src/features/player/store/hiddenStore.ts` | `src/state/hidden_store.rs` | — |
| `src/features/player/store/playerStore.ts` | `src/player/state.rs` | — |
| `src/features/player/ui/CanvasLyricsView.tsx` | `src/features/lyrics/canvas_view.rs` | — |
| `src/features/player/ui/CrossfadeCover.tsx` | `src/features/player/crossfade_cover.rs` | — |
| `src/features/player/ui/EqualizerPicker.tsx` | `src/features/player/equalizer_picker.rs` | — |
| `src/features/player/ui/FullscreenCoverArt.tsx` | ~ `src/ui/` | — |
| `src/features/player/ui/FullscreenFrameGlass.tsx` | ~ `src/ui/` | — |
| `src/features/player/ui/FullscreenPlayer.tsx` | `src/features/player/fullscreen.rs` | — |
| `src/features/player/ui/FullscreenTimeline.tsx` | ~ `src/ui/` | — |
| `src/features/player/ui/FullscreenTopNotch.tsx` | ~ `src/ui/` | — |
| `src/features/player/ui/FullscreenTrackInfo.tsx` | ~ `src/ui/` | — |
| `src/features/player/ui/FullscreenTransportControls.tsx` | ~ `src/ui/` | — |
| `src/features/player/ui/KawarpWrapper.tsx` | `src/features/player/fullscreen/backdrop.rs` | — |
| `src/features/player/ui/LyricsNotchStatus.tsx` | ~ `src/ui/` | — |
| `src/features/player/ui/MiniPlayer.tsx` | `src/features/player/mini_player.rs`<br>`src/features/player/popup.rs` | — |
| `src/features/player/ui/PlayerUiElements.tsx` | `src/features/player/fullscreen/column.rs` | — |
| `src/features/player/ui/SongCard.tsx` | `src/features/player/song_card.rs` | — |
| `src/features/player/ui/SongCardWithMenu.tsx` | `src/features/player/song_card.rs` | — |
| `src/features/player/ui/SpeedPitchPicker.tsx` | `src/features/player/speed_picker.rs` | — |
| `src/features/player/ui/StatsForNerdsModal.tsx` | `src/features/player/stats_modal.rs` | — |
| `src/features/player/ui/TimelineSlider.tsx` | `src/features/player/timeline.rs` | — |
| `src/features/player/ui/VolumePicker.tsx` | `src/features/player/volume_picker.rs` | — |
| `src/features/player/ui/lyricsTopPin.ts` | ~ `src/ui/` | — |
| `src/features/player/ui/morphPlayerIcons.tsx` | `src/features/player/controls/morph_paths.rs` | — |
| `src/features/player/ui/speed/OptionToggle.tsx` | `src/features/player/controls.rs` | — |
| `src/features/player/ui/speed/RulerControl.tsx` | `src/features/player/speed_picker.rs` | — |
| `src/features/player/ui/speed/SpeedPresets.tsx` | ~ `src/ui/` | — |
| `src/features/player/ui/speed/StepperRow.tsx` | ~ `src/ui/` | — |
| `src/features/player/ui/speed/TickRuler.tsx` | `src/features/player/speed_picker/ruler.rs` | — |
| `src/features/profile/api/profileModules.ts` | `src/features/profile/data.rs` | — (локальный профиль) |
| `src/features/profile/api/saveMyProfile.ts` | ~ `src/features/profile/` | — (локальный профиль) |
| `src/features/profile/api/useMyProfile.ts` | `src/features/profile/modal.rs` | — (локальный профиль) |
| `src/features/profile/hooks/useDevProfileArt.ts` | ~ `src/features/profile/` | — (локальный профиль) |
| `src/features/profile/hooks/useProfilePresence.ts` | ~ `src/features/profile/` | — (локальный профиль) |
| `src/features/profile/lib/color.ts` | `src/util/color.rs` | — (локальный профиль) |
| `src/features/profile/lib/formatClock.ts` | ~ `src/features/profile/` | — (локальный профиль) |
| `src/features/profile/lib/formatProfileStats.ts` | `src/features/profile/stats.rs` | — (локальный профиль) |
| `src/features/profile/lib/listeningModules.ts` | ~ `src/features/profile/` | — (локальный профиль) |
| `src/features/profile/lib/moduleLayout.ts` | `src/features/profile/layout.rs` | — (локальный профиль) |
| `src/features/profile/model/profileDraft.ts` | `src/state/profile.rs` | — (локальный профиль) |
| `src/features/profile/model/types.ts` | `src/models.rs`<br>`src/state/shortcuts_store.rs` | — (локальный профиль) |
| `src/features/profile/ui/FriendMark.tsx` | ~ `src/ui/` | — (локальный профиль) |
| `src/features/profile/ui/OnlineDot.tsx` | ~ `src/ui/` | — (локальный профиль) |
| `src/features/profile/ui/ProfileActions.tsx` | `src/features/profile/header.rs` | — (локальный профиль) |
| `src/features/profile/ui/ProfileBioModal.tsx` | `src/features/profile/header.rs` | — (локальный профиль) |
| `src/features/profile/ui/ProfileIdentity.tsx` | `src/features/profile/header.rs` | — (локальный профиль) |
| `src/features/profile/ui/ProfileModal.tsx` | `src/features/profile/modal.rs` | — (локальный профиль) |
| `src/features/profile/ui/ProfileModalTestButton.tsx` | ~ `src/ui/` | — (локальный профиль) |
| `src/features/profile/ui/SharedProfileModal.tsx` | ~ `src/ui/` | — (локальный профиль) |
| `src/features/profile/ui/edit/Press.tsx` | ~ `src/ui/` | — (локальный профиль) |
| `src/features/profile/ui/edit/ProfileEditPanel.tsx` | `src/features/profile/editor.rs` | — (локальный профиль) |
| `src/features/profile/ui/edit/useProfileEditor.tsx` | `src/features/profile/editor.rs` | — (локальный профиль) |
| `src/features/profile/ui/modules/CardMenu.tsx` | ~ `src/ui/` | — (локальный профиль) |
| `src/features/profile/ui/modules/FadeImage.tsx` | ~ `src/ui/` | — (локальный профиль) |
| `src/features/profile/ui/modules/HiddenModules.tsx` | `src/features/profile/grid.rs` | — (локальный профиль) |
| `src/features/profile/ui/modules/ModuleCard.tsx` | `src/features/profile/modules.rs` | — (локальный профиль) |
| `src/features/profile/ui/modules/NowPlayingModule.tsx` | ~ `src/ui/` | — (локальный профиль) |
| `src/features/profile/ui/modules/PinnedPlaylistsModule.tsx` | ~ `src/ui/` | — (локальный профиль) |
| `src/features/profile/ui/modules/PlaceholderModule.tsx` | ~ `src/ui/` | — (локальный профиль) |
| `src/features/profile/ui/modules/ProfileLinks.tsx` | `src/features/profile/modules.rs` | — (локальный профиль) |
| `src/features/profile/ui/modules/ProfileModuleView.tsx` | ~ `src/ui/` | — (локальный профиль) |
| `src/features/profile/ui/modules/ProfileModules.tsx` | `src/features/profile/grid.rs` | — (локальный профиль) |
| `src/features/profile/ui/modules/ProfileModulesStatus.tsx` | ~ `src/ui/` | — (локальный профиль) |
| `src/features/profile/ui/modules/RecentModule.tsx` | ~ `src/ui/` | — (локальный профиль) |
| `src/features/profile/ui/modules/SavedAlbumsModule.tsx` | ~ `src/ui/` | — (локальный профиль) |
| `src/features/profile/ui/modules/TopArtistsModule.tsx` | ~ `src/ui/` | — (локальный профиль) |
| `src/features/profile/ui/modules/TopTracksModule.tsx` | ~ `src/ui/` | — (локальный профиль) |
| `src/features/profile/ui/modules/dragMotion.ts` | ~ `src/ui/` | — (локальный профиль) |
| `src/features/profile/ui/modules/dragState.ts` | ~ `src/ui/` | — (локальный профиль) |
| `src/features/profile/ui/modules/dragTarget.ts` | `src/features/profile/layout.rs` | — (локальный профиль) |
| `src/features/profile/ui/modules/profileOwner.ts` | ~ `src/ui/` | — (локальный профиль) |
| `src/features/profile/ui/modules/useFollowWhileDragging.ts` | ~ `src/ui/` | — (локальный профиль) |
| `src/features/profile/ui/modules/useGlideHeight.ts` | ~ `src/ui/` | — (локальный профиль) |
| `src/features/profile/ui/modules/useModuleDrag.ts` | `src/features/profile/grid.rs` | — (локальный профиль) |
| `src/features/profile/ui/modules/useWindowPointer.ts` | ~ `src/ui/` | — (локальный профиль) |
| `src/features/profile/ui/pickers/AlbumPickerDialog.tsx` | `src/features/profile/pickers.rs` | — (локальный профиль) |
| `src/features/profile/ui/pickers/PlaylistPickerDialog.tsx` | `src/features/profile/pickers.rs` | — (локальный профиль) |
| `src/features/profile/ui/pickers/pickerParts.tsx` | `src/features/profile/pickers.rs` | — (локальный профиль) |
| `src/features/profile/ui/pickers/useModuleControls.tsx` | ~ `src/ui/` | — (локальный профиль) |
| `src/features/search/hooks/useSearchAlbums.ts` | ~ `src/features/search/` | search, music/get_search_suggestions |
| `src/features/search/hooks/useSearchAll.ts` | ~ `src/features/search/` | search, music/get_search_suggestions |
| `src/features/search/hooks/useSearchArtists.ts` | ~ `src/features/search/` | search, music/get_search_suggestions |
| `src/features/search/hooks/useSearchPlaylists.ts` | ~ `src/features/search/` | search, music/get_search_suggestions |
| `src/features/search/hooks/useSearchProfiles.ts` | ~ `src/features/search/` | search, music/get_search_suggestions |
| `src/features/search/hooks/useSearchTracks.ts` | ~ `src/features/search/` | search, music/get_search_suggestions |
| `src/features/search/store/searchHistoryStore.ts` | `src/state/search_history_store.rs` | search, music/get_search_suggestions |
| `src/features/search/ui/ProfileAvatar.tsx` | ~ `src/ui/` | search, music/get_search_suggestions |
| `src/features/search/ui/SearchHistoryList.tsx` | `src/features/search/history.rs` | search, music/get_search_suggestions |
| `src/features/search/ui/SearchResultsList.tsx` | `src/features/search/results.rs` | search, music/get_search_suggestions |
| `src/features/settings/hooks/useAccentSync.ts` | ~ `src/features/settings/` | — |
| `src/features/settings/hooks/useThemeCustomizationSync.ts` | ~ `src/features/settings/` | — |
| `src/features/settings/lib/accentTone.ts` | `src/state/accent_store.rs` | — |
| `src/features/settings/store/accentStore.ts` | `src/state/accent_store.rs` | — |
| `src/features/settings/store/accountCacheStore.ts` | ~ `src/features/settings/` | — |
| `src/features/settings/store/customizationStore.ts` | ~ `src/features/settings/` | — |
| `src/features/settings/store/motionPrefsStore.ts` | `src/state/motion_prefs_store.rs` | — |
| `src/features/settings/ui/SettingsModal.tsx` | `src/features/settings/modal.rs`<br>`src/features/settings/nav.rs` | — |
| `src/features/settings/ui/SettingsNavItem.tsx` | `src/features/settings/sidebar.rs` | — |
| `src/features/settings/ui/SettingsSidebar.tsx` | `src/features/settings/sidebar.rs` | — |
| `src/features/settings/ui/SettingsUserFooter.tsx` | `src/features/settings/sidebar.rs` | — |
| `src/features/settings/ui/controls.tsx` | `src/features/settings/controls.rs` | — |
| `src/features/settings/ui/tabs/AboutBackdrop.tsx` | `src/features/settings/tabs/about/backdrop.rs` | — |
| `src/features/settings/ui/tabs/AboutTab.tsx` | `src/features/settings/tabs/about.rs` | — |
| `src/features/settings/ui/tabs/AboutTabLinks.tsx` | `src/features/settings/tabs/about/links.rs` | — |
| `src/features/settings/ui/tabs/AccentPicker.tsx` | `src/features/settings/tabs/appearance/accent_picker.rs` | — |
| `src/features/settings/ui/tabs/AccountConfirmDialog.tsx` | `src/features/settings/tabs/account/confirm_dialog.rs` | — |
| `src/features/settings/ui/tabs/AccountDeleteDialog.tsx` | ~ `src/ui/` | — |
| `src/features/settings/ui/tabs/AccountDevicesSection.tsx` | ~ `src/ui/` | — |
| `src/features/settings/ui/tabs/AccountEmailDialog.tsx` | ~ `src/ui/` | — |
| `src/features/settings/ui/tabs/AccountFormDialog.tsx` | ~ `src/ui/` | — |
| `src/features/settings/ui/tabs/AccountMethodRows.tsx` | ~ `src/ui/` | — |
| `src/features/settings/ui/tabs/AccountMiniProfile.tsx` | `src/features/settings/tabs/account/mini_profile.rs` | — |
| `src/features/settings/ui/tabs/AccountPasswordDialog.tsx` | ~ `src/ui/` | — |
| `src/features/settings/ui/tabs/AccountTab.tsx` | `src/features/settings/tabs/account.rs` | — |
| `src/features/settings/ui/tabs/AccountTiles.tsx` | `src/features/settings/tabs/account/tiles.rs` | — |
| `src/features/settings/ui/tabs/AppearanceTab.tsx` | `src/features/settings/tabs/appearance.rs` | — |
| `src/features/settings/ui/tabs/DiscordTab.tsx` | `src/features/settings/tabs/discord.rs` | — |
| `src/features/settings/ui/tabs/OverlayTab.tsx` | `src/features/settings/tabs/overlay.rs` | — |
| `src/features/settings/ui/tabs/PlaybackTab.tsx` | `src/features/settings/tabs/playback.rs` | — |
| `src/features/settings/ui/tabs/ShortcutsTab.tsx` | `src/features/settings/tabs/shortcuts.rs` | — |
| `src/features/settings/ui/tabs/StorageDownloadsSection.tsx` | `src/features/settings/tabs/storage/downloads.rs` | — |
| `src/features/settings/ui/tabs/StorageFolderButton.tsx` | `src/features/settings/tabs/storage/folder_button.rs` | — |
| `src/features/settings/ui/tabs/StorageLocationPill.tsx` | `src/features/settings/tabs/storage/location_pill.rs` | — |
| `src/features/settings/ui/tabs/StorageOverview.tsx` | `src/features/settings/tabs/storage/overview.rs` | — |
| `src/features/settings/ui/tabs/StorageSizeAction.tsx` | `src/features/settings/tabs/storage/size_action.rs` | — |
| `src/features/settings/ui/tabs/StorageTab.tsx` | `src/features/settings/tabs/storage.rs` | — |
| `src/features/settings/ui/tabs/ThemePicker.tsx` | `src/features/settings/tabs/appearance/theme_picker.rs` | — |
| `src/features/settings/ui/tabs/YoutubeTab.tsx` | `src/features/settings/tabs/youtube.rs` | — |
| `src/features/settings/ui/tabs/accountFormat.ts` | ~ `src/ui/` | — |
| `src/features/settings/ui/tabs/useAboutAppVersion.ts` | ~ `src/ui/` | — |
| `src/features/settings/ui/tabs/useAccountConnections.ts` | ~ `src/ui/` | — |
| `src/features/share/store/shareStore.ts` | `src/state/share_store.rs` | — (ссылки music.youtube.com) |
| `src/features/share/store/sharesStore.ts` | `src/state/share_store.rs` | — (ссылки music.youtube.com) |
| `src/features/share/ui/ShareModal.tsx` | `src/features/share/modal.rs` | — (ссылки music.youtube.com) |
| `src/features/share/ui/ShareToastBridge.tsx` | ~ `src/ui/` | — (ссылки music.youtube.com) |
| `src/features/shortcuts/store/shortcutsStore.ts` | `src/state/shortcuts_store.rs` | — |
| `src/features/shortcuts/types.ts` | `src/models.rs`<br>`src/state/shortcuts_store.rs` | — |
| `src/features/shortcuts/ui/ResetIcon.tsx` | ~ `src/ui/` | — |
| `src/features/shortcuts/ui/ShortcutRecorder.tsx` | `src/features/settings/tabs/shortcuts/recorder.rs` | — |
| `src/features/shortcuts/utils/shortcutMatching.ts` | `src/state/shortcut_matching.rs` | — |
| `src/features/shortcuts/utils/volumeStep.ts` | ~ `src/features/shortcuts/` | — |
| `src/features/touchbar/contracts.ts` | ~ `src/features/` | — |
| `src/features/touchbar/hooks/useTouchBarSync.ts` | ~ `src/features/` | — |
| `src/features/updater/store/updaterStore.ts` | `src/state/updater_store.rs` | — |
| `src/features/updater/ui/UpdateModal.tsx` | `src/features/updater/dialog.rs` | — |
| `src/features/updater/ui/UpdateToastBridge.tsx` | `src/features/updater/dialog.rs` | — |
| `src/features/youtube-auth/hooks/useYoutubeAccount.ts` | ~ `src/features/youtube_auth/` | OAuth device flow (не InnerTube); account/accounts_list 🔒 |
| `src/features/youtube-auth/hooks/useYoutubeSignInPrompt.ts` | ~ `src/features/youtube_auth/` | OAuth device flow (не InnerTube); account/accounts_list 🔒 |
| `src/features/youtube-auth/lib/announceConnected.ts` | `src/features/youtube_auth/dialog.rs` | OAuth device flow (не InnerTube); account/accounts_list 🔒 |
| `src/features/youtube-auth/store/youtubeSignInStore.ts` | `src/state/youtube_sign_in_store.rs` | OAuth device flow (не InnerTube); account/accounts_list 🔒 |
| `src/features/youtube-auth/ui/ActivationCode.tsx` | `src/features/youtube_auth/activation_panel.rs` | OAuth device flow (не InnerTube); account/accounts_list 🔒 |
| `src/features/youtube-auth/ui/ActivationPanel.tsx` | `src/features/youtube_auth/activation_panel.rs` | OAuth device flow (не InnerTube); account/accounts_list 🔒 |
| `src/features/youtube-auth/ui/LogoPattern.tsx` | `src/features/youtube_auth/logo_pattern.rs` | OAuth device flow (не InnerTube); account/accounts_list 🔒 |
| `src/features/youtube-auth/ui/QrTile.tsx` | `src/features/youtube_auth/activation_panel.rs` | OAuth device flow (не InnerTube); account/accounts_list 🔒 |
| `src/features/youtube-auth/ui/TrackBadge.tsx` | ~ `src/ui/` | OAuth device flow (не InnerTube); account/accounts_list 🔒 |
| `src/features/youtube-auth/ui/YoutubeAccountCard.tsx` | `src/features/settings/tabs/youtube/card.rs` | OAuth device flow (не InnerTube); account/accounts_list 🔒 |
| `src/features/youtube-auth/ui/YoutubeAccountSwitcher.tsx` | `src/features/settings/tabs/youtube/card.rs` | OAuth device flow (не InnerTube); account/accounts_list 🔒 |
| `src/features/youtube-auth/ui/YoutubeSignInNotice.tsx` | `src/features/youtube_auth/dialog.rs` | OAuth device flow (не InnerTube); account/accounts_list 🔒 |
| `src/languages/I18nProvider.tsx` | не перенесён отдельным файлом | — |
| `src/languages/data.ts` | `src/features/profile/data.rs` | — |
| `src/languages/locale.ts` | не перенесён отдельным файлом | — |
| `src/languages/options.tsx` | не перенесён отдельным файлом | — |
| `src/languages/translator.ts` | `src/features/library/plural.rs` | — |
| `src/main.tsx` | `src/main.rs` | — |
| `src/shared/api/api.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/apiError.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/auth-session.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/baseUrl.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/call.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/catalogSearch.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/catalogTracks.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/clientCatalog.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/edgeChallengeSolver.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/edgeKey.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/endpoints/account.ts` | `src/features/settings/tabs/account.rs`<br>`src/innertube/account.rs` | — |
| `src/shared/api/endpoints/auth.ts` | `src/features/auth/mod.rs`<br>`src/innertube/auth.rs` | — |
| `src/shared/api/endpoints/authProof.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/endpoints/catalog.ts` | `src/innertube/catalog/catalog.rs` | search, browse, next, player |
| `src/shared/api/endpoints/friends.ts` | `src/features/friends/mod.rs` | — |
| `src/shared/api/endpoints/hidden.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/endpoints/history.ts` | `src/state/history.rs` | — |
| `src/shared/api/endpoints/imports.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/endpoints/library.ts` | `src/features/library/mod.rs`<br>`src/shell/sidebar/library.rs`<br>`src/state/library.rs` | — |
| `src/shared/api/endpoints/lyrics.ts` | `src/features/lyrics/mod.rs`<br>`src/innertube/lyrics.rs` | next → browse MPLYt… |
| `src/shared/api/endpoints/lyricsEvents.ts` | не перенесён отдельным файлом | next → browse MPLYt… |
| `src/shared/api/endpoints/notifications.ts` | `src/features/notifications/mod.rs` | — |
| `src/shared/api/endpoints/playlists.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/endpoints/profile.ts` | `src/features/profile/mod.rs`<br>`src/state/profile.rs` | — |
| `src/shared/api/endpoints/shares.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/endpoints/wave.ts` | `src/features/home/wave.rs` | next RDAMVM/RDAMPL |
| `src/shared/api/http/clientHeaders.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/http/executeRequest.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/http/failure.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/http/fetchWithTimeout.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/http/request.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/humanCheck.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/localImports.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/media.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/proofOfWork.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/proofOfWork.worker.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/proofOfWorkRunner.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/radioOrigin.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/route.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/signOutTasks.ts` | не перенесён отдельным файлом | — |
| `src/shared/api/track.ts` | `src/innertube/mappers/track.rs`<br>`src/models.rs` | — |
| `src/shared/api/tryFetch.ts` | не перенесён отдельным файлом | — |
| `src/shared/cache/queryCache.ts` | не перенесён отдельным файлом | — |
| `src/shared/cache/screenCache.ts` | не перенесён отдельным файлом | — |
| `src/shared/cache/useCachedResource.ts` | не перенесён отдельным файлом | — |
| `src/shared/config/version.ts` | не перенесён отдельным файлом | — |
| `src/shared/contracts/api.generated.ts` | не перенесён отдельным файлом | — |
| `src/shared/contracts/auth.ts` | `src/features/auth/mod.rs`<br>`src/innertube/auth.rs` | — |
| `src/shared/contracts/catalog.ts` | `src/innertube/catalog/catalog.rs` | — |
| `src/shared/contracts/cover.ts` | `src/util/cover.rs` | — |
| `src/shared/contracts/history.ts` | `src/state/history.rs` | — |
| `src/shared/contracts/imports.ts` | не перенесён отдельным файлом | — |
| `src/shared/contracts/library.ts` | `src/features/library/mod.rs`<br>`src/shell/sidebar/library.rs`<br>`src/state/library.rs` | — |
| `src/shared/contracts/lyrics.ts` | `src/features/lyrics/mod.rs`<br>`src/innertube/lyrics.rs` | — |
| `src/shared/contracts/playlists.ts` | не перенесён отдельным файлом | — |
| `src/shared/contracts/profile.ts` | `src/features/profile/mod.rs`<br>`src/state/profile.rs` | — |
| `src/shared/contracts/recommendations.ts` | не перенесён отдельным файлом | — |
| `src/shared/contracts/track.ts` | `src/innertube/mappers/track.rs`<br>`src/models.rs` | — |
| `src/shared/contracts/users.ts` | не перенесён отдельным файлом | — |
| `src/shared/hooks/useBannerColor.ts` | не перенесён отдельным файлом | — |
| `src/shared/hooks/useDominantDarkColor.ts` | не перенесён отдельным файлом | — |
| `src/shared/hooks/useElementSize.ts` | не перенесён отдельным файлом | — |
| `src/shared/hooks/useHorizontalScroll.ts` | не перенесён отдельным файлом | — |
| `src/shared/hooks/useListReorder.ts` | не перенесён отдельным файлом | — |
| `src/shared/hooks/useScrollFade.ts` | не перенесён отдельным файлом | — |
| `src/shared/hooks/useStableNavigate.ts` | не перенесён отдельным файлом | — |
| `src/shared/hooks/useTweenedNumber.ts` | не перенесён отдельным файлом | — |
| `src/shared/hooks/useWindowDrag.ts` | `src/shell/drag.rs` | — |
| `src/shared/lib/color.ts` | `src/util/color.rs` | — |
| `src/shared/lib/hsvColor.ts` | `src/util/color.rs` | — |
| `src/shared/lib/imageTone.ts` | `src/util/color.rs` | — |
| `src/shared/lib/pageBackdrop.ts` | `src/state/page_backdrop.rs` | — |
| `src/shared/lib/themeReveal.ts` | не перенесён отдельным файлом | — |
| `src/shared/lib/trackArtistNames.ts` | не перенесён отдельным файлом | — |
| `src/shared/lib/utils.ts` | не перенесён отдельным файлом | — |
| `src/shared/media/liner/linerPlayback.ts` | не перенесён отдельным файлом | — |
| `src/shared/media/local/localTrack.ts` | не перенесён отдельным файлом | — |
| `src/shared/media/local/localTrackIds.ts` | не перенесён отдельным файлом | — |
| `src/shared/media/matching/artistScore.ts` | `src/innertube/catalog/artist_score.rs` | — |
| `src/shared/media/matching/artistTitle.ts` | `src/innertube/catalog/artist_title.rs` | — |
| `src/shared/media/matching/artists.ts` | `src/innertube/catalog/artists.rs` | — |
| `src/shared/media/matching/duration.ts` | `src/innertube/catalog/duration.rs` | — |
| `src/shared/media/matching/evaluate.ts` | не перенесён отдельным файлом | — |
| `src/shared/media/matching/findCatalogMatch.ts` | не перенесён отдельным файлом | — |
| `src/shared/media/matching/junk.ts` | `src/innertube/catalog/junk.rs` | — |
| `src/shared/media/matching/phonetic.ts` | `src/innertube/catalog/phonetic.rs` | — |
| `src/shared/media/matching/rankCandidate.ts` | `src/innertube/catalog/rank_candidate.rs` | — |
| `src/shared/media/matching/sameRecording.ts` | `src/innertube/catalog/same_recording.rs` | — |
| `src/shared/media/matching/similarity.ts` | `src/innertube/catalog/similarity.rs` | — |
| `src/shared/media/matching/sourceProfile.ts` | `src/innertube/catalog/source_profile.rs` | — |
| `src/shared/media/matching/titleScore.ts` | `src/innertube/catalog/title_score.rs` | — |
| `src/shared/media/matching/versionTags.ts` | `src/innertube/catalog/version_tags.rs` | — |
| `src/shared/media/saved/savedTracks.ts` | не перенесён отдельным файлом | — |
| `src/shared/media/search/mergeSoundCloudTracks.ts` | ~ `src/features/search/` | — |
| `src/shared/media/search/searchRelevance.ts` | ~ `src/features/search/` | — |
| `src/shared/media/search/soundCloudHitScore.ts` | ~ `src/features/search/` | — |
| `src/shared/media/soundcloud/soundcloudHls.ts` | не перенесён отдельным файлом | — |
| `src/shared/realtime/nowPlayingReporter.ts` | не перенесён отдельным файлом | — |
| `src/shared/realtime/nowPlayingStore.ts` | не перенесён отдельным файлом | — |
| `src/shared/realtime/protocol.ts` | не перенесён отдельным файлом | — |
| `src/shared/realtime/realtime.ts` | не перенесён отдельным файлом | — |
| `src/shared/realtime/realtimeClient.ts` | не перенесён отдельным файлом | — |
| `src/shared/realtime/useNowPlaying.ts` | не перенесён отдельным файлом | — |
| `src/shared/realtime/useRealtimeState.ts` | не перенесён отдельным файлом | — |
| `src/shared/realtime/useRealtimeSync.ts` | не перенесён отдельным файлом | — |
| `src/shared/storage/audioCache.ts` | `src/state/audio_cache.rs`<br>`src/state/cached_tracks_store.rs` | — |
| `src/shared/storage/audioFormat.ts` | не перенесён отдельным файлом | — |
| `src/shared/storage/linerDb.ts` | не перенесён отдельным файлом | — |
| `src/shared/types/track.ts` | `src/innertube/mappers/track.rs`<br>`src/models.rs` | — |
| `src/shared/ui/AccountCard.tsx` | `src/ui/account_card.rs` | — |
| `src/shared/ui/AppleEmojiProvider.tsx` | ~ `src/ui/` | — |
| `src/shared/ui/Button.tsx` | `src/ui/button.rs` | — |
| `src/shared/ui/CircleDitherCanvas.tsx` | `src/ui/circle_dither.rs` | — |
| `src/shared/ui/ColorField.tsx` | `src/ui/color_field.rs` | — |
| `src/shared/ui/ConfirmPill.tsx` | `src/ui/confirm_pill.rs` | — |
| `src/shared/ui/CoverBanner.tsx` | `src/ui/cover_banner.rs` | — |
| `src/shared/ui/CursorFloat.tsx` | `src/ui/tooltip.rs` | — |
| `src/shared/ui/Dialog.tsx` | `src/ui/dialog.rs` | — |
| `src/shared/ui/DialogActions.tsx` | `src/ui/dialog_actions.rs` | — |
| `src/shared/ui/DropdownMenu.tsx` | `src/ui/dropdown_menu.rs` | — |
| `src/shared/ui/EntityHero.tsx` | `src/ui/entity_hero.rs` | — |
| `src/shared/ui/EntityHeroSkeleton.tsx` | `src/ui/entity_hero_skeleton.rs` | — |
| `src/shared/ui/ExplicitBadge.tsx` | `src/ui/explicit_badge.rs` | — |
| `src/shared/ui/FloatingDragCard.tsx` | `src/ui/reorder.rs` | — |
| `src/shared/ui/GlobalTooltip.tsx` | `src/ui/tooltip.rs` | — |
| `src/shared/ui/GrabberIcon.tsx` | `src/ui/reorder.rs` | — |
| `src/shared/ui/HighlightedText.tsx` | `src/ui/highlighted_text.rs` | — |
| `src/shared/ui/IconBadge.tsx` | `src/ui/icon_badge.rs` | — |
| `src/shared/ui/MenuSelect.tsx` | `src/ui/menu_select.rs` | — |
| `src/shared/ui/Notch.tsx` | `src/ui/notch.rs` | — |
| `src/shared/ui/OverlayScrollbar.tsx` | `src/ui/overlay_scrollbar.rs` | — |
| `src/shared/ui/Panel.tsx` | `src/ui/panel.rs` | — |
| `src/shared/ui/PillTabs.tsx` | `src/ui/pill_tabs.rs` | — |
| `src/shared/ui/PlayIcon.tsx` | `src/ui/play_icon.rs` | — |
| `src/shared/ui/PresetPills.tsx` | `src/ui/preset_pills.rs` | — |
| `src/shared/ui/QrCode.tsx` | `src/ui/qr_code.rs` | — |
| `src/shared/ui/ReorderDropPlaceholder.tsx` | `src/ui/reorder.rs` | — |
| `src/shared/ui/RootErrorBoundary.tsx` | ~ `src/ui/` | — |
| `src/shared/ui/RootErrorFallback.tsx` | ~ `src/ui/` | — |
| `src/shared/ui/ScrollableRow.tsx` | `src/ui/scrollable_row.rs` | — |
| `src/shared/ui/ScrollableText.tsx` | `src/ui/scrollable_text.rs` | — |
| `src/shared/ui/SegmentedControl.tsx` | `src/ui/segmented_control.rs` | — |
| `src/shared/ui/Select.tsx` | `src/ui/select.rs` | — |
| `src/shared/ui/Slider.tsx` | `src/ui/slider.rs` | — |
| `src/shared/ui/SourceBadge.tsx` | `src/ui/source_badge.rs` | — |
| `src/shared/ui/StickyHeader.tsx` | `src/ui/sticky_header.rs` | — |
| `src/shared/ui/TextInput.tsx` | `src/ui/text_input.rs` | — |
| `src/shared/ui/Toast.tsx` | `src/ui/toast.rs` | — |
| `src/shared/ui/ToggleSwitch.tsx` | `src/ui/toggle_switch.rs` | — |
| `src/shared/ui/Tooltip.tsx` | `src/ui/tooltip.rs` | — |
| `src/shared/ui/UsageOverview.tsx` | `src/ui/usage_overview.rs` | — |
| `src/shared/ui/UserAvatar.tsx` | `src/ui/user_avatar.rs` | — |
| `src/shared/ui/WindowAnimationContainer.tsx` | ~ `src/ui/` | — |
| `src/shared/ui/islandSurface.ts` | ~ `src/ui/` | — |
| `src/shared/utils/abort.ts` | не перенесён отдельным файлом | — |
| `src/shared/utils/cacheManager.ts` | не перенесён отдельным файлом | — |
| `src/shared/utils/escapeGuard.ts` | не перенесён отдельным файлом | — |
| `src/shared/utils/globalErrorHandlers.ts` | не перенесён отдельным файлом | — |
| `src/shared/utils/json.ts` | `src/innertube/json.rs` | — |
| `src/shared/utils/logger.ts` | не перенесён отдельным файлом | — |
| `src/shared/utils/openProfile.ts` | не перенесён отдельным файлом | — |
| `src/shared/utils/openShared.ts` | не перенесён отдельным файлом | — |
| `src/shared/utils/share.ts` | `src/features/share/mod.rs` | — |
| `src/shared/utils/storage.ts` | `src/features/settings/tabs/storage.rs`<br>`src/storage.rs` | — |
| `src/shared/utils/storedTheme.ts` | не перенесён отдельным файлом | — |
| `src/shared/utils/trackSearch.ts` | `src/features/library/local/search.rs`<br>`src/features/library/playlist_page/tracks.rs`<br>`src/ui/highlighted_text.rs` | — |
| `src/shared/utils/windowVisibility.ts` | не перенесён отдельным файлом | — |
| `src/shared/utils/workerPool.ts` | не перенесён отдельным файлом | — |
| `src/shared/youtube/account/accountPlaylistDetails.ts` | не перенесён отдельным файлом | browse FEmusic_liked… 🔒, account/accounts_list 🔒 |
| `src/shared/youtube/account/accountPlaylists.ts` | не перенесён отдельным файлом | browse FEmusic_liked… 🔒, account/accounts_list 🔒 |
| `src/shared/youtube/account/playlistAuthor.ts` | не перенесён отдельным файлом | browse FEmusic_liked… 🔒, account/accounts_list 🔒 |
| `src/shared/youtube/account/tvBrowse.ts` | не перенесён отдельным файлом | browse FEmusic_liked… 🔒, account/accounts_list 🔒 |
| `src/shared/youtube/account/tvTiles.ts` | не перенесён отдельным файлом | browse FEmusic_liked… 🔒, account/accounts_list 🔒 |
| `src/shared/youtube/auth/signInRequest.ts` | ~ `src/features/auth/` | — |
| `src/shared/youtube/auth/tvDeviceFlow.ts` | ~ `src/features/auth/` | — |
| `src/shared/youtube/auth/tvOauthClient.ts` | ~ `src/features/auth/` | — |
| `src/shared/youtube/auth/tvTokens.ts` | ~ `src/features/auth/` | — |
| `src/shared/youtube/auth/youtubeAccount.ts` | `src/innertube/account.rs` | — |
| `src/shared/youtube/auth/youtubeAuthSession.ts` | ~ `src/features/auth/` | — |
| `src/shared/youtube/auth/youtubePreferences.ts` | `src/innertube/auth.rs`<br>`src/state/youtube_sign_in_store.rs` | — |
| `src/shared/youtube/catalog.ts` | `src/innertube/catalog/catalog.rs` | — |
| `src/shared/youtube/innertube/chunkedAudioDownload.ts` | ~ `src/innertube/` | player |
| `src/shared/youtube/innertube/innertubeAudio.ts` | ~ `src/innertube/` | player |
| `src/shared/youtube/innertube/innertubeAudioFormats.ts` | ~ `src/innertube/` | player |
| `src/shared/youtube/innertube/innertubeClient.ts` | ~ `src/innertube/` | player |
| `src/shared/youtube/innertube/playbackProfiles.ts` | `src/innertube/profiles.rs` | player |
| `src/shared/youtube/innertube/profileAudio.ts` | ~ `src/innertube/` | player |
| `src/shared/youtube/innertube/streamProbe.ts` | ~ `src/innertube/` | player |
| `src/shared/youtube/innertube/userAgentOverride.ts` | ~ `src/innertube/` | player |
| `src/shared/youtube/innertube/webRemixAudio.ts` | ~ `src/innertube/` | player |
| `src/shared/youtube/playlist/youtubeHeader.ts` | не перенесён отдельным файлом | browse VL… + continuation |
| `src/shared/youtube/playlist/youtubePlaylist.ts` | не перенесён отдельным файлом | browse VL… + continuation |
| `src/shared/youtube/playlist/youtubePlaylistTracks.ts` | не перенесён отдельным файлом | browse VL… + continuation |
| `src/shared/youtube/playlist/youtubeUrl.ts` | не перенесён отдельным файлом | browse VL… + continuation |
| `src/shared/youtube/playlist/youtubeVideoMeta.ts` | не перенесён отдельным файлом | browse VL… + continuation |
| `src/shared/youtube/session/visitorSession.ts` | не перенесён отдельным файлом | sw.js_data (visitorData) |
| `src/shared/youtube/tv/tvAudio.ts` | не перенесён отдельным файлом | player (TVHTML5) 🔒 |
| `src/shared/youtube/tv/tvMediaSource.ts` | не перенесён отдельным файлом | player (TVHTML5) 🔒 |
| `src/shared/youtube/tv/tvPlayerRequest.ts` | не перенесён отдельным файлом | player (TVHTML5) 🔒 |
| `src/shared/youtube/tv/tvPlayerResponse.ts` | не перенесён отдельным файлом | player (TVHTML5) 🔒 |
| `src/shared/youtube/tv/tvPrepare.ts` | не перенесён отдельным файлом | player (TVHTML5) 🔒 |
| `src/shared/youtube/tv/tvSabr.ts` | не перенесён отдельным файлом | player (TVHTML5) 🔒 |
| `src/shared/youtube/tv/tvWorker.ts` | не перенесён отдельным файлом | player (TVHTML5) 🔒 |
| `src/widgets/header/lib/useHistoryNavigation.ts` | не перенесён отдельным файлом | — |
| `src/widgets/header/ui/Header.tsx` | `src/features/profile/header.rs`<br>`src/shell/header.rs`<br>`src/shell/right_drawer/header.rs` | — |
| `src/widgets/header/ui/HistoryNavIsland.tsx` | ~ `src/ui/` | — |
| `src/widgets/sidebar/ui/Sidebar.tsx` | `src/features/settings/sidebar.rs`<br>`src/shell/sidebar.rs` | — |
| `src/widgets/sidebar/ui/SidebarLibrary.tsx` | `src/shell/sidebar/library.rs` | — |
| `src/widgets/sidebar/ui/SidebarNavItems.tsx` | ~ `src/ui/` | — |
| `src/widgets/sidebar/ui/SidebarSettingsButton.tsx` | ~ `src/ui/` | — |
