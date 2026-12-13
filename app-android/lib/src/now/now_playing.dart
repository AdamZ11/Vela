/// Most szól (D · Teljes kép): a borító kitölti a képernyő felső részét, alján a cím és az
/// előadó; minőségcímkék (J4); hullámformás idősáv (H2); vezérlők fehér lejátszógombbal, töltés
/// közben színes gyűrűvel (V1); alul lebegő dokk: kimenet, dalszöveg, sor, Connect (D2).
library;

import 'dart:ui';

import 'package:flutter/physics.dart';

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
void openNowPlaying(BuildContext context) => Navigator.of(context, rootNavigator: true).push(NowPlayingRoute());

/// A Most szól útvonala: alulról csúszik fel, és ujjal is húzható (a lejátszósávról felfelé
/// nyílik, a Most szólon lefelé zár), az ujjat követve.
class NowPlayingRoute extends PageRoute<void> {
  /// Húzás közben (és a húzás utáni beállásnál) a helyzet egyenesen követi az animációt;
  /// különben gyorsulva-lassulva csúszik.
  bool linear = false;

  @override
  Color? get barrierColor => null;
  @override
  String? get barrierLabel => null;
  @override
  bool get opaque => false;
  @override
  bool get maintainState => true;
  @override
  Duration get transitionDuration => const Duration(milliseconds: 340);
  @override
  Duration get reverseTransitionDuration => const Duration(milliseconds: 260);

  /// Az útvonal animációja: húzáskor ezt léptetjük.
  AnimationController get drag => controller!;

  @override
  Widget buildPage(BuildContext context, Animation<double> animation, Animation<double> secondaryAnimation) => const NowPlayingPage();

  @override
  Widget buildTransitions(BuildContext context, Animation<double> animation, Animation<double> secondaryAnimation, Widget child) => AnimatedBuilder(
        animation: animation,
        child: child,
        builder: (context, child) {
          final t = animation.value;
          final v = linear ? t : (animation.status == AnimationStatus.reverse ? Curves.easeInCubic : Curves.easeOutCubic).transform(t);
          if (!linear) return FractionalTranslation(translation: Offset(0, 1 - v), child: child);
          // Z3 · Lap rugóval: húzás közben lapként követi az ujjat: a sarkai lekerekednek, kicsit
          // összébb húzódik; a rugós visszaugrás túllőhet (v > 1), ezt a lap nem mutatja.
          final pulled = (1 - v).clamp(0.0, 1.0);
          return FractionalTranslation(
            translation: Offset(0, 1 - v.clamp(0.0, 1.0)),
            child: Transform.scale(
              scale: 1 - 0.06 * (pulled * 4).clamp(0.0, 1.0),
              alignment: Alignment.topCenter,
              child: ClipRRect(borderRadius: BorderRadius.vertical(top: Radius.circular(32 * (pulled * 6).clamp(0.0, 1.0))), child: child),
            ),
          );
        },
      );
}

/// Lefelé húzás a Most szólon: az útvonal az ujjat követi, elengedésre bezár vagy visszaáll.
class _NowDrag {
  _NowDrag(this.route, this.navigator) {
    navigator.didStartUserGesture();
    route.linear = true;
  }

  final NowPlayingRoute route;
  final NavigatorState navigator;

  void update(double dy, double height) {
    if (height > 0) route.drag.value -= dy / height;
  }

  /// Elengedéskor: a sebesség (lefelé pozitív, px/s) és a helyzet dönt, nyitva marad-e. Bezár,
  /// ha a képernyő negyedénél tovább húzták, vagy lefelé pöccintették; különben rugósan
  /// visszaugrik (Z3).
  void end(double velocity, [double height = 0]) {
    if (!route.isActive) {
      // Közben máshová navigáltak, az útvonal már nincs a navigátorban: nincs mit bezárni.
      route.linear = false;
      if (navigator.mounted) navigator.didStopUserGesture();
      return;
    }
    final c = route.drag;
    // Ha közben más került fölé, nem zárunk (a pop azt a másikat zárná be): visszaáll.
    final open = !route.isCurrent || !(velocity > 500 || (velocity >= -500 && c.value < 0.75));
    final from = c.value;
    void done() {
      route.linear = false;
      navigator.didStopUserGesture();
    }

    if (open) {
      final still = MediaQuery.maybeDisableAnimationsOf(navigator.context) ?? false;
      final back = still || height <= 0
          ? c.animateTo(1, duration: Duration(milliseconds: (340 * (1 - from)).clamp(120, 340).round()), curve: Curves.easeOutCubic)
          // Rugó: a „Visszafogott” tempóhoz illő, enyhe túllövéssel.
          : c.animateWith(SpringSimulation(const SpringDescription(mass: 1, stiffness: 420, damping: 30), from, 1, -velocity / height));
      back.whenCompleteOrCancel(() {
        // A rugó a tűrésen belül áll meg: pontosan a helyére tesszük.
        if (route.isActive && !c.isAnimating && c.value != 1) c.value = 1;
        done();
      });
      return;
    } else {
      navigator.pop();
      if (from > 0 && c.status != AnimationStatus.dismissed) {
        c.animateBack(0, duration: Duration(milliseconds: (300 * from).clamp(120, 300).round()), curve: Curves.easeOutCubic);
      }
    }
    if (c.isAnimating) {
      late final AnimationStatusListener listener;
      listener = (status) {
        if (status == AnimationStatus.completed || status == AnimationStatus.dismissed) {
          c.removeStatusListener(listener);
          done();
        }
      };
      c.addStatusListener(listener);
    } else {
      done();
    }
  }
}

/// Húzható terület: a lejátszósávon ([opening]) felfelé húzva nyitja a Most szólt, a Most
/// szólon lefelé húzva zárja. A lap az ujjat követi, elengedésre beáll.
class NowPlayingDragArea extends StatefulWidget {
  const NowPlayingDragArea({super.key, required this.opening, required this.child, this.onTap});
  final bool opening;
  final Widget child;
  final VoidCallback? onTap;

  @override
  State<NowPlayingDragArea> createState() => _NowPlayingDragAreaState();
}

class _NowPlayingDragAreaState extends State<NowPlayingDragArea> with SingleTickerProviderStateMixin {
  /// Zárás: a Most szól útvonalát húzzuk.
  _NowDrag? _drag;

  /// Nyitás: az útvonal megnyitása megszakítaná az ujj követését (a navigátor ilyenkor
  /// elengedi az érintéseket), ezért húzás közben egy előnézet követi az ujjat a fedőrétegen,
  /// és csak elengedéskor nyílik meg az útvonal, ugyanonnan.
  OverlayEntry? _preview;
  late final AnimationController _open = AnimationController(vsync: this);

  /// Húzással nyitva a borító nem repül át (a repülés a gombnyomásos nyitás animációjához
  /// igazodik): a lap viszi magával.
  bool _noHero = false;

  double get _height => MediaQuery.sizeOf(context).height;

  void _update(DragUpdateDetails d) {
    if (widget.opening) {
      if (_preview == null) {
        if (d.delta.dy >= 0 || _open.isAnimating) return;
        setState(() => _noHero = true);
        _open.value = 0;
        _preview = OverlayEntry(
          builder: (_) => AnimatedBuilder(
            animation: _open,
            builder: (_, child) => FractionalTranslation(translation: Offset(0, 1 - _open.value), child: child),
            child: const NowPlayingPage(),
          ),
        );
        Overlay.of(context, rootOverlay: true).insert(_preview!);
      }
      if (_height > 0) _open.value -= d.delta.dy / _height;
      return;
    }
    if (_drag == null) {
      final route = ModalRoute.of(context);
      if (route is! NowPlayingRoute || !route.isCurrent) return;
      _drag = _NowDrag(route, route.navigator!);
    }
    _drag!.update(d.delta.dy, _height);
  }

  void _end(double velocity) {
    _drag?.end(velocity, _height);
    _drag = null;
    final preview = _preview;
    if (preview == null) return;
    final from = _open.value;
    if (velocity < -500 || (velocity <= 500 && from > 0.3)) {
      // Megnyílik az útvonal onnan, ahol az előnézet tart, és az előnézet eltűnik.
      final route = NowPlayingRoute()..linear = true;
      Navigator.of(context, rootNavigator: true).push(route);
      route.drag.value = from;
      route.drag
          .animateTo(1, duration: Duration(milliseconds: (340 * (1 - from)).clamp(120, 340).round()), curve: Curves.easeOutCubic)
          .whenCompleteOrCancel(() {
        route.linear = false;
        if (mounted) setState(() => _noHero = false);
      });
      _removePreview();
    } else {
      _open
          .animateBack(0, duration: Duration(milliseconds: (300 * from).clamp(120, 300).round()), curve: Curves.easeOutCubic)
          .whenCompleteOrCancel(() {
        _removePreview();
        if (mounted) setState(() => _noHero = false);
      });
    }
  }

  void _removePreview() {
    _preview?.remove();
    _preview?.dispose();
    _preview = null;
  }

  @override
  void dispose() {
    _drag?.end(0);
    _removePreview();
    _open.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => GestureDetector(
        onTap: widget.onTap,
        onVerticalDragUpdate: _update,
        onVerticalDragEnd: (d) => _end(d.primaryVelocity ?? 0),
        onVerticalDragCancel: () => _end(0),
        child: HeroMode(enabled: !_noHero, child: widget.child),
      );
}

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
    final local = ref.watch(automixSettingsProvider);
    // Távvezérléskor a lejátszó eszköz Automixa.
    final automix = s.remote == null ? local : AutomixSettings(on: s.remote!.automix, length: s.remote!.automixLength.round());
    final remote = s.remote;

    void close() => Navigator.of(context).maybePop();

    final size = MediaQuery.sizeOf(context);
    // D · Teljes kép: a borító a képernyő felső részét kitölti, a cím az alján úszik.
    final coverHeight = (width * 1.1).clamp(260.0, size.height * 0.56);
    final peaks = track == null ? null : ref.watch(waveformProvider(track.id)).value;
    // J4: a formátum címkéje, mellette az állapot (bit-perfect, átkódolva, átúsztatás, Connect).
    final format = remote == null ? view.chips.firstOrNull : null;
    var status = s.outputError != null ? 'Kimeneti hiba' : qualityLine(s, view);
    if (format != null && status.startsWith('${format.$1} · ')) status = status.substring(format.$1.length + 3);
    final mixing = s.automix.active != null || remote != null;
    final bitPerfect = s.verdict?.bitPerfect ?? false;
    final chips = <Widget>[
      if (format != null) FormatTag(format.$1, tone: format.$2),
      if (status.isNotEmpty && status != format?.$1)
        FormatTag(status,
            tone: s.outputError != null
                ? TagTone.warning
                : mixing
                    ? TagTone.hiRes
                    : (bitPerfect ? TagTone.success : TagTone.neutral)),
    ];

    return Scaffold(
      backgroundColor: const Color(0xFF060609),
      body: NowPlayingDragArea(
        opening: false,
        child: Stack(fit: StackFit.expand, children: [
          NowBackground(item: item),
          // A borító, teljes szélességben; alul a háttérbe olvad.
          Positioned(left: 0, right: 0, top: 0, height: coverHeight, child: _CoverPager(height: coverHeight)),
          Positioned(
            left: 0,
            right: 0,
            top: 0,
            height: coverHeight + 1,
            child: const IgnorePointer(
              child: DecoratedBox(
                decoration: BoxDecoration(
                  gradient: LinearGradient(
                    begin: Alignment.topCenter,
                    end: Alignment.bottomCenter,
                    colors: [Color(0x8C060609), Color(0x00060609), Color(0x00060609), Color(0xB3060609), Color(0xFF060609)],
                    stops: [0, 0.22, 0.5, 0.82, 1],
                  ),
                ),
              ),
            ),
          ),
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
              const Spacer(),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: 24),
                child: Row(crossAxisAlignment: CrossAxisAlignment.end, children: [
                  Expanded(
                    child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                      Text(view.title,
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
                          style: VelaTypography.h1.copyWith(fontSize: 30, height: 1.12, letterSpacing: -0.6, color: c.textPrimary)),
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
                      icon: HeartIcon(filled: fav, size: 26),
                    ),
                ]),
              ),
              const SizedBox(height: 12),
              // J4: minőségcímkék; koppintásra a jelút.
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: 24),
                child: GestureDetector(
                  onTap: remote != null ? () => showConnectSheet(context) : () => showSignalSheet(context),
                  child: Align(
                    alignment: Alignment.centerLeft,
                    child: Wrap(spacing: 6, runSpacing: 6, children: chips),
                  ),
                ),
              ),
              const SizedBox(height: 16),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: 24),
                child: VelaSeekBar(
                  position: s.position,
                  duration: s.duration,
                  onSeek: player.seek,
                  peaks: peaks,
                  highlight: automix.on ? automixHighlight(s)?.$1 : null,
                  highlightStrong: s.automix.active != null,
                ),
              ),
              if (s.automix.active != null)
                Align(
                  alignment: Alignment.centerRight,
                  child: Padding(
                    padding: const EdgeInsets.only(right: 14),
                    child: TextButton(
                      onPressed: player.skipTransition,
                      child: Text('Átmenet kihagyása', style: VelaTypography.bodySm.copyWith(color: c.textPrimary)),
                    ),
                  ),
                )
              else
                const SizedBox(height: 12),
              // V1: fehér kör; töltés közben körülötte a színes gyűrű forog.
              Row(mainAxisAlignment: MainAxisAlignment.spaceEvenly, children: [
                VelaIconButton(icon: VelaIcons.shuffle, label: 'Keverés', active: s.shuffle, size: 48, iconSize: 22, onPressed: () => player.setShuffle(!s.shuffle)),
                VelaIconButton(icon: VelaIcons.previous, label: 'Előző', size: 56, iconSize: 30, onPressed: player.previous),
                VelaPlayButton(playing: s.playing, size: 66, loading: s.loading, loadingRing: true, onPressed: player.togglePlay),
                VelaIconButton(icon: VelaIcons.next, label: 'Következő', size: 56, iconSize: 30, onPressed: player.next),
                _AutomixButton(on: automix.on, progress: s.automix.active == null ? null : transitionProgress(s.automix.active!, s.position)),
              ]),
              const SizedBox(height: 18),
              // D2: lebegő dokk: kimenet, dalszöveg, sor, Connect.
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 0, 16, 12),
                child: GlassPanel(
                  radius: 22,
                  padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
                  child: Row(children: [
                    Expanded(
                      child: remote != null
                          ? _DockOutput(
                              label: remote.name,
                              color: c.brandAmber,
                              icon: const ConnectGlyph(size: 18),
                              onTap: () => showConnectSheet(context),
                            )
                          : _DockOutput(
                              label: outputPill(s),
                              color: s.output?.shared ?? true ? c.textSecondary : c.statusSuccessText,
                              icon: VelaSvgIcon(s.output?.shared ?? true ? VelaIcons.speaker : VelaIcons.usb,
                                  size: 18, color: s.output?.shared ?? true ? c.textSecondary : c.statusSuccessText),
                              onTap: () => showSignalSheet(context),
                            ),
                    ),
                    if (track != null) TopIcon(VelaIcons.lyrics, tooltip: 'Dalszöveg', color: c.textSecondary, onPressed: () => openLyrics(context)),
                    TopIcon(VelaIcons.queue, tooltip: 'Lejátszási sor', color: c.textSecondary, onPressed: () => showQueueSheet(context)),
                    if (remote == null) const ConnectButton(),
                  ]),
                ),
              ),
            ]),
          ),
        ]),
      ),
    );
  }
}

/// A dokk kimenetgombja: ikon és a kimenet (vagy a Connect-eszköz) neve.
class _DockOutput extends StatelessWidget {
  const _DockOutput({required this.label, required this.color, required this.icon, required this.onTap});
  final String label;
  final Color color;
  final Widget icon;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => Semantics(
        button: true,
        label: 'Kimenet: $label',
        child: InkWell(
          borderRadius: BorderRadius.circular(16),
          onTap: onTap,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 12),
            child: Row(children: [
              icon,
              const SizedBox(width: 8),
              Flexible(child: Text(label, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodySm.copyWith(color: color, fontWeight: FontWeight.w600))),
            ]),
          ),
        ),
      );
}

/// A nagy borító: jobbra-balra húzva az előző / következő szám a sorból (a szomszédos borító
/// már húzás közben látszik). A sor léptetésekor magától odalapoz.
class _CoverPager extends ConsumerStatefulWidget {
  const _CoverPager({required this.height});
  final double height;

  @override
  ConsumerState<_CoverPager> createState() => _CoverPagerState();
}

class _CoverPagerState extends ConsumerState<_CoverPager> {
  late final PageController _pages = PageController(initialPage: ref.read(playerProvider).index ?? 0);
  bool _dragging = false;

  @override
  void dispose() {
    _pages.dispose();
    super.dispose();
  }

  bool _onScroll(ScrollNotification n) {
    if (n is ScrollStartNotification && n.dragDetails != null) _dragging = true;
    if (n is ScrollEndNotification && _dragging) {
      _dragging = false;
      final s = ref.read(playerProvider);
      final now = s.index ?? 0;
      final page = (_pages.page ?? now.toDouble()).round();
      if (page != now && page >= 0 && page < s.queue.length) {
        final player = ref.read(playerProvider.notifier);
        // Előre a „következő” (a javaslatok átugrását is jelzi), vissza a sor előző száma.
        page == now + 1 ? player.next() : player.jump(page);
      }
    }
    return false;
  }

  @override
  Widget build(BuildContext context) {
    final s = ref.watch(playerProvider);
    final index = s.index ?? 0;
    ref.listen(playerProvider.select((s) => s.index), (_, i) {
      if (i == null || _dragging || !_pages.hasClients) return;
      final at = _pages.page ?? i.toDouble();
      if (at.round() == i) return;
      if ((at - i).abs() > 1.5 || MediaQuery.maybeDisableAnimationsOf(context) == true) {
        _pages.jumpToPage(i);
      } else {
        _pages.animateToPage(i, duration: VelaMotion.slow, curve: VelaMotion.standard);
      }
    });
    return SizedBox(
      height: widget.height,
      child: NotificationListener<ScrollNotification>(
        onNotification: _onScroll,
        child: PageView.builder(
          controller: _pages,
          clipBehavior: Clip.hardEdge,
          itemCount: s.queue.length,
          itemBuilder: (context, i) => AnimatedBuilder(
            animation: _pages,
            builder: (context, child) {
              // A szomszédos borító halványabb, ahogy beúszik.
              final at = _pages.hasClients && _pages.position.haveDimensions ? (_pages.page ?? index.toDouble()) : index.toDouble();
              final d = (at - i).abs().clamp(0.0, 1.0);
              return Opacity(opacity: 1 - 0.45 * d, child: child);
            },
            child: _BigCover(item: s.queue[i], height: widget.height, hero: i == index),
          ),
        ),
      ),
    );
  }
}

class _BigCover extends ConsumerWidget {
  const _BigCover({required this.item, required this.height, required this.hero});
  final QueueItem item;
  final double height;
  final bool hero;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final view = ref.watch(trackViewProvider(item));
    final track = item.track;
    final image = track?.cover == null ? view.cover : ref.watch(coverImageProvider((track!.cover, 1024)));
    final cover = SizedBox(
      height: height,
      width: double.infinity,
      child: image == null
          ? DecoratedBox(
              decoration: const BoxDecoration(
                gradient: LinearGradient(begin: Alignment.topLeft, end: Alignment.bottomRight, colors: [Color(0xFF1F2430), Color(0xFF0F1117)]),
              ),
              child: Center(child: VelaSvgIcon(VelaIcons.disc, size: height * 0.22, color: context.vela.textMuted.withValues(alpha: 0.5))),
            )
          : Image(image: image, fit: BoxFit.cover, gaplessPlayback: true, filterQuality: FilterQuality.medium),
    );
    return hero ? Hero(tag: 'now-cover', transitionOnUserGestures: true, child: cover) : cover;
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
