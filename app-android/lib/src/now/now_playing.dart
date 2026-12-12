/// Most szól (S2): elmosott borító a háttérben; „Lejátszás innen”; nagy borító; cím, előadó,
/// szív; üvegpanelen a tekerősáv és a minőség („DSD128 · bit-perfect”); vezérlők; alul a
/// kimenet és a sor.
library;

import 'dart:ui';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

import '../actions/track_sheet.dart';
import '../library/album_page.dart';
import '../library/artist_page.dart';
import '../shell/nav.dart';
import '../settings/automix_page.dart';
import '../widgets.dart';
import 'connect_sheet.dart';
import 'lyrics_page.dart';
import 'queue_sheet.dart';
import 'signal_sheet.dart';

/// A Most szól megnyitása (alulról csúszik fel).
void openNowPlaying(BuildContext context) => Navigator.of(context, rootNavigator: true).push(
      PageRouteBuilder<void>(
        opaque: false,
        transitionDuration: const Duration(milliseconds: 320),
        reverseTransitionDuration: const Duration(milliseconds: 240),
        pageBuilder: (_, _, _) => const NowPlayingPage(),
        transitionsBuilder: (_, a, _, child) => SlideTransition(
          position: Tween(begin: const Offset(0, 1), end: Offset.zero).animate(CurvedAnimation(parent: a, curve: Curves.easeOutCubic, reverseCurve: Curves.easeInCubic)),
          child: child,
        ),
      ),
    );

/// A minőség rövid felirata a lejátszósávban: „24/96 · bit-perfect”, „Opus 256 · átkódolva”.
String qualityLine(PlayerViewState s, TrackView view) {
  final remote = s.remote;
  if (remote != null) return [remote.name, ?remote.format].join(' · ');
  final active = s.automix.active;
  if (active != null) return 'Átúsztatás · ${transitionProgressText(active, s.position)}';
  final transcoded = transcodedAs(s.current);
  final source = s.source ?? view.format;
  final res = source != null ? shortResolution(source) : (view.chips.firstOrNull?.$1 ?? '');
  if (transcoded != null) return '${source != null ? res : transcoded.label} · átkódolva';
  final v = s.verdict;
  if (v == null) return res;
  return v.bitPerfect ? '$res · bit-perfect' : '$res · ${v.chipText.toLowerCase()}';
}

class NowPlayingPage extends ConsumerWidget {
  const NowPlayingPage({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final s = ref.watch(playerProvider);
    final item = s.current;
    if (item == null) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (context.mounted) Navigator.of(context).maybePop();
      });
      return const ColoredBox(color: Color(0xFF060609));
    }
    final view = ref.watch(trackViewProvider(item));
    final track = item.track;
    final player = ref.read(playerProvider.notifier);
    final fav = track != null && (ref.watch(favoritesProvider).value?.tracks.contains(track.id) ?? false);
    final from = s.from;
    final width = MediaQuery.sizeOf(context).width;
    final coverSize = (width - 2 * 26).clamp(200.0, 330.0);
    final bitPerfect = s.verdict?.bitPerfect ?? false;
    final local = ref.watch(automixSettingsProvider);
    // Távvezérléskor a lejátszó eszköz Automixa.
    final automix = s.remote == null ? local : AutomixSettings(on: s.remote!.automix, length: s.remote!.automixLength.round());
    final remote = s.remote;
    final mixing = (s.automix.active != null && s.outputError == null) || remote != null;

    void close() => Navigator.of(context).maybePop();

    return Scaffold(
      backgroundColor: const Color(0xFF060609),
      body: GestureDetector(
        onVerticalDragEnd: (d) {
          if ((d.primaryVelocity ?? 0) > 500) close();
        },
        child: Stack(fit: StackFit.expand, children: [
          NowBackground(item: item),
          SafeArea(
            child: Column(children: [
              SizedBox(
                height: 56,
                child: Row(children: [
                  const SizedBox(width: 6),
                  TopIcon(VelaIcons.chevronDown, tooltip: 'Bezárás', onPressed: close),
                  Expanded(
                    child: GestureDetector(
                      onTap: from?.albumId == null
                          ? null
                          : () {
                              close();
                              openPage(ref, AlbumPage(id: from!.albumId!));
                            },
                      child: Column(mainAxisAlignment: MainAxisAlignment.center, children: [
                        Text('LEJÁTSZÁS INNEN', style: VelaTypography.labelCaps.copyWith(color: c.textSecondary, fontSize: 10)),
                        const SizedBox(height: 2),
                        Text(from?.name ?? view.album ?? 'Sor',
                            maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
                      ]),
                    ),
                  ),
                  TopIcon(
                    VelaIcons.more,
                    tooltip: 'Műveletek',
                    onPressed: track == null ? null : () => showTrackSheet(context, ref, TrackTarget.track(track, from: from)),
                  ),
                  const SizedBox(width: 6),
                ]),
              ),
              const Spacer(flex: 2),
              Hero(
                tag: 'now-cover',
                child: Container(
                  width: coverSize,
                  height: coverSize,
                  decoration: BoxDecoration(
                    borderRadius: BorderRadius.circular(22),
                    boxShadow: const [BoxShadow(color: Color(0x99000000), blurRadius: 50, offset: Offset(0, 24))],
                  ),
                  child: CoverBox(
                    image: track?.cover == null ? view.cover : ref.watch(coverImageProvider((track!.cover, 1024))),
                    size: coverSize,
                    radius: 22,
                  ),
                ),
              ),
              const Spacer(flex: 2),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: 26),
                child: Row(children: [
                  Expanded(
                    child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                      Text(view.title, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.h2.copyWith(fontSize: 24, color: c.textPrimary)),
                      const SizedBox(height: 4),
                      GestureDetector(
                        onTap: track?.artistId == null
                            ? null
                            : () {
                                close();
                                openPage(ref, ArtistPage(id: track!.artistId!, name: track.shownArtist));
                              },
                        child: Text(view.artist ?? '',
                            maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodyLg.copyWith(color: c.textSecondary)),
                      ),
                    ]),
                  ),
                  if (track != null)
                    IconButton(
                      tooltip: fav ? 'Eltávolítás a kedvencek közül' : 'Kedvencekhez',
                      onPressed: () {
                        final container = ProviderScope.containerOf(context, listen: false);
                        container.read(favoritesProvider.notifier).toggleTrack(track.id).catchError((Object e) => showErrorIn(container, 'A kedvenc nem változott', e));
                      },
                      icon: VelaSvgIcon(fav ? VelaIcons.heartFilled : VelaIcons.heart, size: 26, color: fav ? c.brandPink : c.textPrimary),
                    ),
                ]),
              ),
              const SizedBox(height: 18),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: 18),
                child: GlassPanel(
                  radius: 18,
                  padding: const EdgeInsets.fromLTRB(16, 14, 16, 10),
                  child: Column(children: [
                    VelaSeekBar(
                      position: s.position,
                      duration: s.duration,
                      onSeek: player.seek,
                      highlight: automix.on ? automixHighlight(s)?.$1 : null,
                      highlightStrong: s.automix.active != null,
                    ),
                    const SizedBox(height: 6),
                    GestureDetector(
                      onTap: remote != null ? () => showConnectSheet(context) : () => showSignalSheet(context),
                      child: Row(mainAxisAlignment: MainAxisAlignment.center, children: [
                        StatusDot(
                            color: s.outputError != null
                                ? c.statusDanger
                                : mixing
                                    ? c.brandAmber
                                    : (bitPerfect ? c.statusSuccess : c.statusWarning),
                            size: 7),
                        const SizedBox(width: 7),
                        Flexible(
                          child: Text(s.outputError != null ? 'Kimeneti hiba' : qualityLine(s, view),
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: VelaTypography.mono.copyWith(fontSize: 12, color: mixing ? c.brandAmber : (bitPerfect ? c.statusSuccessText : c.textSecondary))),
                        ),
                      ]),
                    ),
                    if (s.automix.active case final active?) ...[
                      const SizedBox(height: 10),
                      TransitionProgressBar(value: transitionProgress(active, s.position), height: 3),
                      Align(
                        alignment: Alignment.centerRight,
                        child: TextButton(
                          onPressed: player.skipTransition,
                          child: Text('Átmenet kihagyása', style: VelaTypography.bodySm.copyWith(color: c.textPrimary)),
                        ),
                      ),
                    ],
                  ]),
                ),
              ),
              const SizedBox(height: 18),
              Row(mainAxisAlignment: MainAxisAlignment.spaceEvenly, children: [
                VelaIconButton(icon: VelaIcons.shuffle, label: 'Keverés', active: s.shuffle, size: 48, iconSize: 22, onPressed: () => player.setShuffle(!s.shuffle)),
                VelaIconButton(icon: VelaIcons.previous, label: 'Előző', size: 56, iconSize: 30, onPressed: player.previous),
                VelaPlayButton(playing: s.playing, size: 66, onPressed: player.togglePlay),
                VelaIconButton(icon: VelaIcons.next, label: 'Következő', size: 56, iconSize: 30, onPressed: player.next),
                _AutomixButton(on: automix.on, progress: s.automix.active == null ? null : transitionProgress(s.automix.active!, s.position)),
              ]),
              const Spacer(),
              Padding(
                padding: const EdgeInsets.fromLTRB(22, 0, 14, 10),
                child: Row(children: [
                  if (remote != null)
                    GestureDetector(
                      onTap: () => showConnectSheet(context),
                      child: Container(
                        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 7),
                        decoration: BoxDecoration(
                          color: c.brandAmber.withValues(alpha: 0.1),
                          border: Border.all(color: c.brandAmber.withValues(alpha: 0.45)),
                          borderRadius: BorderRadius.circular(999),
                        ),
                        child: Row(mainAxisSize: MainAxisSize.min, children: [
                          const ConnectGlyph(size: 16),
                          const SizedBox(width: 7),
                          ConstrainedBox(
                            constraints: BoxConstraints(maxWidth: width * 0.5),
                            child: Text(remote.name, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodySm.copyWith(color: c.brandAmber)),
                          ),
                        ]),
                      ),
                    )
                  else
                  GestureDetector(
                    onTap: () => showSignalSheet(context),
                    child: Container(
                      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 7),
                      decoration: BoxDecoration(color: const Color(0x1AFFFFFF), borderRadius: BorderRadius.circular(999)),
                      child: Row(mainAxisSize: MainAxisSize.min, children: [
                        VelaSvgIcon(s.output?.shared ?? true ? VelaIcons.speaker : VelaIcons.usb,
                            size: 16, color: s.output?.shared ?? true ? c.textSecondary : c.statusSuccessText),
                        const SizedBox(width: 7),
                        ConstrainedBox(
                          constraints: BoxConstraints(maxWidth: width * 0.5),
                          child: Text(outputPill(s),
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: VelaTypography.bodySm.copyWith(color: s.output?.shared ?? true ? c.textSecondary : c.statusSuccessText)),
                        ),
                      ]),
                    ),
                  ),
                  const Spacer(),
                  if (remote == null) const ConnectButton(),
                  if (track != null) TopIcon(VelaIcons.lyrics, tooltip: 'Dalszöveg', onPressed: () => openLyrics(context)),
                  TopIcon(VelaIcons.queue, tooltip: 'Lejátszási sor', onPressed: () => showQueueSheet(context)),
                ]),
              ),
            ]),
          ),
        ]),
      ),
    );
  }
}

/// Az Automix gombja a vezérlők sorában: koppintásra ki/be, hosszan nyomva a beállításai.
class _AutomixButton extends ConsumerWidget {
  const _AutomixButton({required this.on, this.progress});
  final bool on;
  final double? progress;

  @override
  Widget build(BuildContext context, WidgetRef ref) => Tooltip(
        message: on ? 'Automix bekapcsolva' : 'Automix kikapcsolva',
        child: Semantics(
          button: true,
          toggled: on,
          label: 'Automix',
          child: InkResponse(
            radius: 26,
            onTap: () => toggleAutomix(ref),
            onLongPress: () => openAutomixPage(context),
            child: SizedBox.square(dimension: 48, child: Center(child: AutomixGlyph(size: 26, muted: !on, progress: progress))),
          ),
        ),
      );
}

/// A Most szól és a dalszöveg háttere: a borító elmosva, lefelé sötétedve.
class NowBackground extends ConsumerWidget {
  const NowBackground({super.key, required this.item});
  final QueueItem item;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final track = item.track;
    final bg = track?.cover == null ? ref.watch(trackViewProvider(item)).cover : ref.watch(coverImageProvider((track!.cover, 256)));
    return Stack(fit: StackFit.expand, children: [
      if (bg != null)
        ImageFiltered(
          imageFilter: ImageFilter.blur(sigmaX: 50, sigmaY: 50, tileMode: TileMode.decal),
          child: Opacity(opacity: 0.75, child: Image(image: bg, fit: BoxFit.cover, gaplessPlayback: true)),
        ),
      const DecoratedBox(
        decoration: BoxDecoration(
          gradient: LinearGradient(
            begin: Alignment.topCenter,
            end: Alignment.bottomCenter,
            colors: [Color(0x66060609), Color(0x99060609), Color(0xF2060609)],
            stops: [0, 0.5, 1],
          ),
        ),
      ),
    ]);
  }
}

/// Kimenet a jelútból (a mini lejátszón is): USB DAC zölden, a telefon keverője szürkén.
bool isBitPerfectUsb(PlayerViewState s) => s.output != null && !s.output!.shared && s.deviceOpen;

/// A formátum a mini lejátszóhoz.
String miniFormat(PlayerViewState s, TrackView view) {
  final source = s.source ?? view.format;
  if (source != null) return shortResolution(source);
  return view.chips.firstOrNull?.$1 ?? '';
}

/// A lejátszás formátumának kodekneve (`FLAC`, `DSD`), ha ismert.
String? codecOf(SourceFormat? f) => f == null ? null : codecName(f.codec);
