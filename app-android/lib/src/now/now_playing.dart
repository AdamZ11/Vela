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
          return FractionalTranslation(translation: Offset(0, 1 - v), child: child);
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

  /// Elengedéskor: a sebesség (lefelé pozitív, px/s) és a helyzet dönt, nyitva marad-e.
  void end(double velocity) {
    if (!route.isActive) {
      // Közben máshová navigáltak, az útvonal már nincs a navigátorban: nincs mit bezárni.
      route.linear = false;
      if (navigator.mounted) navigator.didStopUserGesture();
      return;
    }
    final c = route.drag;
    // Ha közben más került fölé, nem zárunk (a pop azt a másikat zárná be): visszaáll.
    final open = !route.isCurrent || !(velocity > 500 || (velocity >= -500 && c.value < 0.7));
    final from = c.value;
    if (open) {
      c.animateTo(1, duration: Duration(milliseconds: (340 * (1 - from)).clamp(120, 340).round()), curve: Curves.easeOutCubic);
    } else {
      navigator.pop();
      if (from > 0 && c.status != AnimationStatus.dismissed) {
        c.animateBack(0, duration: Duration(milliseconds: (300 * from).clamp(120, 300).round()), curve: Curves.easeOutCubic);
      }
    }
    void done() {
      route.linear = false;
      navigator.didStopUserGesture();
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
    _drag?.end(velocity);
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
      body: NowPlayingDragArea(
        opening: false,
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
              _CoverPager(size: coverSize),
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
                      icon: HeartIcon(filled: fav, size: 26),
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
                VelaPlayButton(playing: s.playing, size: 66, loading: s.loading, onPressed: player.togglePlay),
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

/// A nagy borító: jobbra-balra húzva az előző / következő szám a sorból (a szomszédos borító
/// már húzás közben látszik). A sor léptetésekor magától odalapoz.
class _CoverPager extends ConsumerStatefulWidget {
  const _CoverPager({required this.size});
  final double size;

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
      height: widget.size,
      child: NotificationListener<ScrollNotification>(
        onNotification: _onScroll,
        child: PageView.builder(
          controller: _pages,
          clipBehavior: Clip.none,
          itemCount: s.queue.length,
          itemBuilder: (context, i) => AnimatedBuilder(
            animation: _pages,
            builder: (context, child) {
              // A szomszédos borító kicsit kisebb és halványabb, ahogy beúszik.
              final at = _pages.hasClients && _pages.position.haveDimensions ? (_pages.page ?? index.toDouble()) : index.toDouble();
              final d = (at - i).abs().clamp(0.0, 1.0);
              return Opacity(opacity: 1 - 0.35 * d, child: Transform.scale(scale: 1 - 0.1 * d, child: child));
            },
            child: Center(child: _BigCover(item: s.queue[i], size: widget.size, hero: i == index)),
          ),
        ),
      ),
    );
  }
}

class _BigCover extends ConsumerWidget {
  const _BigCover({required this.item, required this.size, required this.hero});
  final QueueItem item;
  final double size;
  final bool hero;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final view = ref.watch(trackViewProvider(item));
    final track = item.track;
    final cover = Container(
      width: size,
      height: size,
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(22),
        boxShadow: const [BoxShadow(color: Color(0x99000000), blurRadius: 50, offset: Offset(0, 24))],
      ),
      child: CoverBox(
        image: track?.cover == null ? view.cover : ref.watch(coverImageProvider((track!.cover, 1024))),
        size: size,
        radius: 22,
      ),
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
