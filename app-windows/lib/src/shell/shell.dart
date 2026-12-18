import 'dart:async';

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../library/album_page.dart';
import '../library/albums_page.dart';
import '../library/artists_page.dart';
import '../library/discover_page.dart';
import '../library/folders_page.dart';
import '../library/home_page.dart';
import '../library/lists_page.dart';
import '../library/search_page.dart';
import '../library/settings_page.dart';
import '../library/track_menu.dart' show openContextMenus;
import '../library/tracks_page.dart';
import '../library/videos_page.dart';
import '../lyrics/lyrics_page.dart';
import '../now_playing/cover_background.dart';
import '../now_playing/now_playing_page.dart';
import 'automix_pill.dart';
import 'collection_tabs.dart';
import 'connect_pill.dart';
import 'nav.dart';
import 'player_bar.dart';
import 'queue_panel.dart';
import 'sidebar.dart';
import 'top_bar.dart';

/// A zenetár váza: oldalsáv, felső sáv, oldal, lejátszósáv; fölötte a „Most szól”.
class Shell extends ConsumerWidget {
  const Shell({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final current = ref.watch(playerProvider.select((s) => s.current));
    final color = ref.watch(queueItemColorProvider(current));
    final dest = ref.watch(navProvider.select((n) => n.current));
    final nav = ref.read(navProvider.notifier);
    final player = ref.read(playerProvider.notifier);
    listenConnect(ref);

    return CallbackShortcuts(
      bindings: {
        const SingleActivator(LogicalKeyboardKey.space): player.togglePlay,
        const SingleActivator(LogicalKeyboardKey.mediaPlayPause): player.togglePlay,
        const SingleActivator(LogicalKeyboardKey.mediaTrackNext): player.next,
        const SingleActivator(LogicalKeyboardKey.mediaTrackPrevious): player.previous,
        const SingleActivator(LogicalKeyboardKey.arrowRight, control: true): player.next,
        const SingleActivator(LogicalKeyboardKey.arrowLeft, control: true): player.previous,
        const SingleActivator(LogicalKeyboardKey.keyF, control: true): () => ref.read(searchFocusProvider).requestFocus(),
        const SingleActivator(LogicalKeyboardKey.keyK, control: true): () => ref.read(searchFocusProvider).requestFocus(),
        const SingleActivator(LogicalKeyboardKey.arrowLeft, alt: true): nav.back,
        const SingleActivator(LogicalKeyboardKey.arrowRight, alt: true): nav.forward,
      },
      child: Focus(
        autofocus: true,
        // Ctrl+A: Automix ki/be – szövegmezőben marad a „mindent kijelöl”.
        onKeyEvent: (node, e) {
          final ctrl = HardwareKeyboard.instance.isControlPressed;
          if (e is! KeyDownEvent || !ctrl || e.logicalKey != LogicalKeyboardKey.keyA) return KeyEventResult.ignored;
          if (FocusManager.instance.primaryFocus?.context?.findAncestorWidgetOfExactType<EditableText>() != null) return KeyEventResult.ignored;
          toggleAutomix(ref);
          return KeyEventResult.handled;
        },
        child: Listener(
          // Az egér oldalsó gombjai: vissza / előre.
          onPointerDown: (e) {
            if (e.buttons & kBackMouseButton != 0) nav.back();
            if (e.buttons & kForwardMouseButton != 0) nav.forward();
          },
          child: Scaffold(
            backgroundColor: const Color(0xFF08080A),
            body: Stack(
              fit: StackFit.expand,
              children: [
                CoverBackground(color: color),
                Padding(
                  padding: const EdgeInsets.all(VelaSpace.s3),
                  child: Column(children: [
                    Expanded(
                      child: Row(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                        const Sidebar(),
                        const SizedBox(width: VelaSpace.s4),
                        Expanded(
                          child: Padding(
                            padding: const EdgeInsets.fromLTRB(VelaSpace.s4, VelaSpace.s3, VelaSpace.s4, 0),
                            child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                              const ShellTopBar(),
                              const _OfflineBanner(),
                              const SizedBox(height: VelaSpace.s6),
                              Expanded(
                                child: AnimatedSwitcher(
                                  duration: VelaMotion.base,
                                  switchInCurve: VelaMotion.standard,
                                  transitionBuilder: (child, a) => FadeTransition(opacity: a, child: child),
                                  child: KeyedSubtree(key: ValueKey(dest), child: _page(dest)),
                                ),
                              ),
                            ]),
                          ),
                        ),
                      ]),
                    ),
                    const SizedBox(height: VelaSpace.s3),
                    const RemoteBanner(),
                    const PlayerBar(),
                  ]),
                ),
                const _NowPlayingLayer(),
                const _QueueHost(),
              ],
            ),
          ),
        ),
      ),
    );
  }

  static Widget _page(Dest d) => isCollection(d) ? CollectionFrame(current: d, child: _view(d)) : _view(d);

  static Widget _view(Dest d) => switch (d) {
        HomeDest() => const HomePage(),
        DiscoverDest() => const DiscoverPage(),
        SearchDest(:final query) => SearchPage(query: query),
        AlbumsDest() => AlbumsPage(dest: d),
        AlbumDest() => AlbumPage(dest: d),
        TracksDest() => const TracksPage(),
        ArtistsDest() => const ArtistsPage(),
        ArtistDest() => ArtistPage(dest: d),
        FoldersDest() => FoldersPage(dest: d),
        PlaylistsDest() => const PlaylistsPage(),
        PlaylistDest() => PlaylistPage(dest: d),
        SettingsDest(:final section) => SettingsPage(section: section),
        LyricsDest() => const LyricsPage(),
        VideosDest() => const VideosPage(),
        VideoDest() => VideoPage(dest: d),
      };
}

/// A Most szól alulról csúszik be, és lefelé (vagy Esc-re) tűnik el. A saját animációi (forgó
/// lemez, jelút) csak addig futnak, amíg látszik: a kiúszás végéig. A be- és kiúszást magát nem
/// szabad leállítani, különben bezáráskor állóképként a zenetár fölött marad.
class _NowPlayingLayer extends ConsumerStatefulWidget {
  const _NowPlayingLayer();

  @override
  ConsumerState<_NowPlayingLayer> createState() => _NowPlayingLayerState();
}

class _NowPlayingLayerState extends ConsumerState<_NowPlayingLayer> {
  /// Épp lecsúszik: az animációi még futnak.
  var _closing = false;

  @override
  Widget build(BuildContext context) {
    final open = ref.watch(nowPlayingOpenProvider);
    final hasTrack = ref.watch(playerProvider.select((s) => s.current != null));
    final videoId = ref.watch(playerProvider.select((s) => s.current?.video?.id));
    ref.listen(nowPlayingOpenProvider, (was, now) {
      if (was == true && !now) setState(() => _closing = true);
    });
    return IgnorePointer(
      ignoring: !open,
      child: ExcludeFocus(
        excluding: !open,
        child: AnimatedSlide(
          duration: VelaMotion.page,
          curve: open ? VelaMotion.enter : VelaMotion.exit,
          offset: Offset(0, open ? 0 : 1),
          onEnd: () {
            if (mounted && _closing) setState(() => _closing = false);
          },
          child: AnimatedOpacity(
            duration: VelaMotion.page,
            opacity: open ? 1 : 0,
            child: TickerMode(
              enabled: open || _closing,
              child: switch ((open || hasTrack, videoId)) {
                (false, _) => const SizedBox(),
                (true, final int id) => VideoNowPlaying(videoId: id),
                _ => NowPlayingPage(onClose: ref.read(nowPlayingOpenProvider.notifier).close),
              },
            ),
          ),
        ),
      ),
    );
  }
}

/// A lejátszási sor panelje jobbra, a lejátszósáv fölött (a Most szól fölött is).
class _QueueHost extends ConsumerWidget {
  const _QueueHost();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final open = ref.watch(queuePanelOpenProvider);
    return Positioned(
      right: 24,
      top: 64,
      bottom: 104,
      width: 400,
      child: AnimatedSwitcher(
        duration: VelaMotion.base,
        switchInCurve: VelaMotion.enter,
        switchOutCurve: VelaMotion.exit,
        transitionBuilder: (child, a) => FadeTransition(
          opacity: a,
          child: SlideTransition(position: Tween(begin: const Offset(0.08, 0), end: Offset.zero).animate(a), child: child),
        ),
        child: open
            ? TapRegion(
                key: const ValueKey('sor'),
                groupId: queueTapGroup,
                // Mellé kattintva bezárul; a panelből nyitott menüben vagy ablakban tett kattintás nem számít.
                onTapOutside: (_) {
                  if (openContextMenus.value > 0) return;
                  if (!(ModalRoute.of(context)?.isCurrent ?? true)) return;
                  ref.read(queuePanelOpenProvider.notifier).close();
                },
                child: const QueuePanel(),
              )
            : const SizedBox(key: ValueKey('nincs')),
      ),
    );
  }
}

/// 10 mp kapcsolat nélkül: piros sáv a tartalom fölött, „Most” gombbal.
class _OfflineBanner extends ConsumerStatefulWidget {
  const _OfflineBanner();

  @override
  ConsumerState<_OfflineBanner> createState() => _OfflineBannerState();
}

class _OfflineBannerState extends ConsumerState<_OfflineBanner> {
  Timer? _tick;

  @override
  void dispose() {
    _tick?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final status = ref.watch(connectionProvider);
    if (status.online) {
      _tick?.cancel();
      _tick = null;
    } else {
      _tick ??= Timer.periodic(const Duration(seconds: 1), (_) => setState(() {}));
    }
    final show = status.bannerAt(DateTime.now());
    final secs = status.nextRetry == null ? 0 : (status.nextRetry!.difference(DateTime.now()).inMilliseconds / 1000).ceil().clamp(0, 99);
    return AnimatedSize(
      duration: VelaMotion.base,
      curve: VelaMotion.standard,
      child: !show
          ? const SizedBox(width: double.infinity)
          : Padding(
              padding: const EdgeInsets.only(top: VelaSpace.s4),
              child: Container(
                padding: const EdgeInsets.fromLTRB(VelaSpace.s4, VelaSpace.s2, VelaSpace.s2, VelaSpace.s2),
                decoration: BoxDecoration(
                  color: c.statusDanger.withValues(alpha: 0.14),
                  borderRadius: BorderRadius.circular(VelaRadius.card),
                  border: Border.all(color: c.statusDanger.withValues(alpha: 0.45)),
                ),
                child: Row(children: [
                  VelaSvgIcon(VelaIcons.wifiOff, size: 16, color: const Color(0xFFFCA5A5)),
                  const SizedBox(width: VelaSpace.s3),
                  Expanded(
                    child: Text.rich(
                      TextSpan(children: [
                        const TextSpan(text: 'A szerver nem érhető el. ', style: TextStyle(fontWeight: FontWeight.w700, color: Color(0xFFFCA5A5))),
                        TextSpan(text: 'A már betöltött szám szól tovább. ${secs > 0 ? 'Újrapróbálás $secs mp múlva.' : 'Újrapróbálás…'}'),
                      ]),
                      style: VelaTypography.bodySm.copyWith(color: c.textSecondary),
                    ),
                  ),
                  TextButton(
                    onPressed: () => ref.read(connectionProvider.notifier).check(),
                    style: TextButton.styleFrom(foregroundColor: c.textPrimary, backgroundColor: const Color(0x1FFFFFFF), shape: const StadiumBorder()),
                    child: const Text('Most'),
                  ),
                ]),
              ),
            ),
    );
  }
}
