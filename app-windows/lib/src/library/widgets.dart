import 'dart:math' as math;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_ui/vela_ui.dart';

import '../player_controller.dart';
import '../server/covers.dart';
import '../track_view.dart';
import '../ui/widgets.dart';
import 'data.dart';
import 'track_menu.dart';

/// A minőségi szűrők (kezdőlap, albumok, dalok).
const qualityFilters = <(Quality?, String)>[
  (null, 'Összes'),
  (Quality.hires, 'Hi-Res'),
  (Quality.dsd, 'DSD'),
  (Quality.cd, 'CD-minőség'),
  (Quality.lossy, 'Veszteséges'),
];

/// A formátumcímke szövege: `DSF · DSD128`, `FLAC · 24/96`.
String formatTagText(AudioFormat f) => f.codecLabel == f.resolution ? f.format : '${f.codecLabel} · ${f.resolution}';

/// Oldalcím a szám mellett („Albumok  230 album”).
class PageTitle extends StatelessWidget {
  const PageTitle(this.title, {super.key, this.count, this.trailing});
  final String title;
  final String? count;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Row(
      crossAxisAlignment: CrossAxisAlignment.end,
      children: [
        Expanded(
          child: Row(crossAxisAlignment: CrossAxisAlignment.end, children: [
            Flexible(child: Text(title, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.display.copyWith(fontSize: 40, color: c.textPrimary))),
            if (count != null) ...[
              const SizedBox(width: VelaSpace.s3),
              Padding(padding: const EdgeInsets.only(bottom: 8), child: Text(count!, style: VelaTypography.body.copyWith(color: c.textSecondary))),
            ],
          ]),
        ),
        if (trailing != null) ...[const SizedBox(width: VelaSpace.s4), trailing!],
      ],
    );
  }
}

/// Szakaszcím jobbra „Összes” hivatkozással.
class SectionHeader extends StatelessWidget {
  const SectionHeader(this.title, {super.key, this.onAll});
  final String title;
  final VoidCallback? onAll;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Padding(
      padding: const EdgeInsets.only(bottom: VelaSpace.s4),
      child: Row(children: [
        Text(title, style: VelaTypography.title.copyWith(color: c.textPrimary)),
        const Spacer(),
        if (onAll != null)
          TextButton(
            onPressed: onAll,
            style: TextButton.styleFrom(foregroundColor: c.brandAmber, textStyle: VelaTypography.bodySm.copyWith(decoration: TextDecoration.underline)),
            child: const Text('Összes'),
          ),
      ]),
    );
  }
}

/// Albumkártya (G4): fénylő borító, cím, előadó · év, formátumcímke. Rámutatva megemelkedik.
class AlbumCard extends ConsumerStatefulWidget {
  const AlbumCard({super.key, required this.album, required this.onOpen, this.onPlay});
  final AlbumSummary album;
  final VoidCallback onOpen;
  final VoidCallback? onPlay;

  @override
  ConsumerState<AlbumCard> createState() => _AlbumCardState();
}

class _AlbumCardState extends ConsumerState<AlbumCard> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final a = widget.album;
    final cover = ref.watch(coverImageProvider((a.cover, 256)));
    final glow = _hover && a.cover != null ? ref.watch(serverCoverColorProvider(a.cover!)).value : null;
    return ContextMenuArea(
      target: () => MenuTarget(
        load: () async => (await ref.read(albumDetailProvider((a.id, null)).future)).tracks,
        album: a,
        artist: a.artist,
        from: PlayingFrom(a.title, 'album', albumId: a.id),
        play: widget.onPlay,
      ),
      child: MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: Semantics(
        button: true,
        label: '${a.title}, ${a.artist.name}${a.year != null ? ', ${a.year}' : ''}, ${a.format}',
        child: GestureDetector(
          onTap: widget.onOpen,
          onDoubleTap: widget.onPlay,
          child: AnimatedSlide(
            duration: VelaMotion.base,
            curve: VelaMotion.standard,
            offset: Offset(0, _hover ? -0.02 : 0),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                AspectRatio(
                  aspectRatio: 1,
                  child: AnimatedContainer(
                    duration: VelaMotion.base,
                    decoration: BoxDecoration(
                      borderRadius: BorderRadius.circular(VelaRadius.card),
                      boxShadow: [
                        BoxShadow(
                          color: (glow ?? Colors.black).withValues(alpha: glow != null ? 0.55 : 0.45),
                          blurRadius: _hover ? 36 : 20,
                          offset: Offset(0, _hover ? 14 : 8),
                        ),
                      ],
                    ),
                    child: LayoutBuilder(
                      builder: (context, box) => Stack(fit: StackFit.expand, children: [
                        CoverBox(image: cover, size: box.maxWidth, radius: VelaRadius.card),
                        if (widget.onPlay != null)
                          Positioned(
                            right: 10,
                            bottom: 10,
                            child: AnimatedOpacity(
                              duration: VelaMotion.fast,
                              opacity: _hover ? 1 : 0,
                              child: VelaPlayButton(playing: false, size: 42, onPressed: _hover ? widget.onPlay : null),
                            ),
                          ),
                      ]),
                    ),
                  ),
                ),
                const SizedBox(height: VelaSpace.s3),
                Text(a.title, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
                Text(
                  [a.artist.name, if (a.year != null) '${a.year}'].join(' · '),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: VelaTypography.meta.copyWith(color: c.textSecondary),
                ),
                const SizedBox(height: VelaSpace.s2),
                FormatTag(formatTagText(a), tone: toneOfServer(a.quality)),
              ],
            ),
          ),
        ),
      ),
      ),
    );
  }
}

/// Albumrács (G4): a hely kitöltésével, legfeljebb 200 px-es kártyák.
SliverGrid albumGrid(List<AlbumSummary> albums, {required void Function(AlbumSummary) onOpen, void Function(AlbumSummary)? onPlay}) => SliverGrid(
      gridDelegate: const SliverGridDelegateWithMaxCrossAxisExtent(
        maxCrossAxisExtent: 210,
        mainAxisSpacing: VelaSpace.s6,
        crossAxisSpacing: VelaSpace.s5,
        childAspectRatio: 0.66,
      ),
      delegate: SliverChildBuilderDelegate(
        (context, i) => AlbumCard(album: albums[i], onOpen: () => onOpen(albums[i]), onPlay: onPlay == null ? null : () => onPlay(albums[i])),
        childCount: albums.length,
      ),
    );

/// Vízszintes albumsor (kezdőlap): egy sornyi kártya.
class AlbumRow extends StatelessWidget {
  const AlbumRow({super.key, required this.albums, required this.onOpen, this.onPlay});
  final List<AlbumSummary> albums;
  final void Function(AlbumSummary) onOpen;
  final void Function(AlbumSummary)? onPlay;

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(builder: (context, box) {
      const gap = VelaSpace.s5;
      final n = math.max(2, ((box.maxWidth + gap) / (180 + gap)).floor());
      final w = (box.maxWidth - gap * (n - 1)) / n;
      final shown = albums.take(n).toList();
      return Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          for (final (i, a) in shown.indexed) ...[
            if (i > 0) const SizedBox(width: gap),
            SizedBox(width: w, child: AlbumCard(album: a, onOpen: () => onOpen(a), onPlay: onPlay == null ? null : () => onPlay!(a))),
          ],
        ],
      );
    });
  }
}

/// A szóló szám jele: három mozgó hangoszlop (szünetben áll).
class PlayingBars extends StatefulWidget {
  const PlayingBars({super.key, required this.playing, this.color});
  final bool playing;
  final Color? color;

  @override
  State<PlayingBars> createState() => _PlayingBarsState();
}

class _PlayingBarsState extends State<PlayingBars> with SingleTickerProviderStateMixin {
  late final _c = AnimationController(vsync: this, duration: VelaMotion.nowPlayingIndicatorCycle);

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _sync();
  }

  @override
  void didUpdateWidget(PlayingBars old) {
    super.didUpdateWidget(old);
    _sync();
  }

  void _sync() {
    final reduce = MediaQuery.maybeDisableAnimationsOf(context) ?? false;
    if (widget.playing && !reduce) {
      if (!_c.isAnimating) _c.repeat();
    } else {
      _c.stop();
    }
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final color = widget.color ?? context.vela.actionAccentText;
    return Semantics(
      label: widget.playing ? 'Most szól' : 'Szünetel',
      child: AnimatedBuilder(
        animation: _c,
        builder: (context, _) => SizedBox(
          width: 14,
          height: 12,
          child: Row(
            mainAxisAlignment: MainAxisAlignment.spaceBetween,
            crossAxisAlignment: CrossAxisAlignment.end,
            children: [
              for (var i = 0; i < 3; i++)
                Container(
                  width: 3,
                  height: 3 + 9 * (0.5 + 0.5 * math.sin((_c.value + i * 0.3) * 2 * math.pi)).abs() * (widget.playing ? 1 : 0.4),
                  decoration: BoxDecoration(color: color, borderRadius: BorderRadius.circular(1)),
                ),
            ],
          ),
        ),
      ),
    );
  }
}

/// A szerver száma szól-e most (a sorokon a kiemeléshez).
final playingTrackIdProvider = Provider<(int?, bool)>((ref) {
  final s = ref.watch(playerProvider);
  return (s.current?.track?.id, s.playing);
});

/// Egy dal sora (R4): sorszám (vagy borító), cím és előadó, album, formátum, idő.
/// Dupla kattintásra lejátszás innen.
class TrackRow extends ConsumerStatefulWidget {
  const TrackRow({
    super.key,
    required this.track,
    required this.number,
    required this.onPlay,
    this.showCover = true,
    this.showAlbum = true,
    this.fileColumn = false,
    this.menu,
    this.leading,
  });

  final Track track;
  final int number;
  final VoidCallback onPlay;
  final bool showCover;
  final bool showAlbum;

  /// Az albumoldalon a fájl adatai az album helyett („DSF · 5,6 MHz · 1 bit”).
  final bool fileColumn;

  /// A jobb klikkes menü; alapból a szám menüje, a „Lejátszás” az [onPlay].
  final MenuTarget Function()? menu;

  /// A sor elejére (pl. fogantyú a listák rendezéséhez).
  final Widget? leading;

  @override
  ConsumerState<TrackRow> createState() => _TrackRowState();
}

class _TrackRowState extends ConsumerState<TrackRow> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final t = widget.track;
    final (playingId, playing) = ref.watch(playingTrackIdProvider);
    final current = playingId == t.id;
    final titleColor = current ? c.actionAccentText : c.textPrimary;
    return ContextMenuArea(
      target: widget.menu ?? () => MenuTarget.track(t, play: widget.onPlay),
      child: MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: Semantics(
        button: true,
        label: '${t.title}, ${t.shownArtist}${current ? ', most szól' : ''}',
        hint: 'Dupla kattintás: lejátszás innen',
        child: GestureDetector(
          onDoubleTap: widget.onPlay,
          child: AnimatedContainer(
            duration: VelaMotion.fast,
            height: 56,
            padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s3),
            decoration: BoxDecoration(
              color: current ? const Color(0x1FFFFFFF) : (_hover ? const Color(0x0FFFFFFF) : Colors.transparent),
              borderRadius: BorderRadius.circular(VelaRadius.control),
            ),
            child: Row(
              children: [
                ?widget.leading,
                SizedBox(
                  width: 36,
                  child: _hover && !current
                      ? GestureDetector(onTap: widget.onPlay, child: VelaSvgIcon(VelaIcons.play, size: 14, color: c.textPrimary))
                      : current
                          ? Align(alignment: Alignment.centerLeft, child: PlayingBars(playing: playing))
                          : Text('${widget.number}', style: VelaTypography.mono.copyWith(color: c.textMuted)),
                ),
                if (widget.showCover) ...[
                  CoverBox(image: ref.watch(coverImageProvider((t.cover, 128))), size: 40),
                  const SizedBox(width: VelaSpace.s3),
                ],
                Expanded(
                  flex: 5,
                  child: Column(
                    mainAxisAlignment: MainAxisAlignment.center,
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(t.title, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: titleColor)),
                      Text(t.shownArtist, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.meta.copyWith(color: c.textSecondary)),
                    ],
                  ),
                ),
                if (widget.fileColumn)
                  Expanded(flex: 4, child: Text(trackFileLine(t), maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)))
                else if (widget.showAlbum)
                  Expanded(flex: 4, child: Text(t.albumTitle, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodySm.copyWith(color: c.textSecondary))),
                SizedBox(width: 110, child: Align(alignment: Alignment.centerLeft, child: FormatTag(t.resolution, tone: toneOfServer(t.quality)))),
                SizedBox(
                  width: 56,
                  child: Text(formatDurationMs(t.durationMs), textAlign: TextAlign.right, style: VelaTypography.mono.copyWith(color: c.textSecondary)),
                ),
              ],
            ),
          ),
        ),
      ),
      ),
    );
  }
}

/// A szám fájljának adatai: `DSF · 5,6 MHz · 1 bit`, `FLAC · 96 kHz · 24 bit`.
String trackFileLine(Track t) {
  final rate = t.sampleRate >= 1000000
      ? '${(t.sampleRate / 1e6).toStringAsFixed(1).replaceAll('.', ',')} MHz'
      : '${_trimmed(t.sampleRate / 1000)} kHz';
  return '${t.codecLabel} · $rate · ${t.dsd ? 1 : (t.bits ?? 16)} bit';
}

String _trimmed(double v) => v == v.roundToDouble() ? '${v.round()}' : v.toStringAsFixed(1).replaceAll('.', ',');

/// Oszlopfejléc a dallistákhoz.
class TrackHeader extends StatelessWidget {
  const TrackHeader({super.key, this.showCover = true, this.middle = 'Album'});
  final bool showCover;
  final String? middle;

  @override
  Widget build(BuildContext context) {
    final st = VelaTypography.labelCaps.copyWith(color: context.vela.textMuted);
    return Padding(
      padding: const EdgeInsets.fromLTRB(VelaSpace.s3, VelaSpace.s2, VelaSpace.s3, VelaSpace.s2),
      child: Row(children: [
        SizedBox(width: 36, child: Text('#', style: st)),
        if (showCover) const SizedBox(width: 52),
        Expanded(flex: 5, child: Text('CÍM', style: st)),
        if (middle != null) Expanded(flex: 4, child: Text(middle!.toUpperCase(), style: st)),
        SizedBox(width: 110, child: Text('FORMÁTUM', style: st)),
        SizedBox(width: 56, child: Text('IDŐ', textAlign: TextAlign.right, style: st)),
      ]),
    );
  }
}

/// Üres állapot: a Vela jel szaggatott rajza, cím, szöveg, gomb.
class EmptyNote extends StatelessWidget {
  const EmptyNote({super.key, required this.title, required this.text, this.action});
  final String title;
  final String text;
  final Widget? action;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Center(
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 48, horizontal: 24),
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 460),
          child: Column(mainAxisSize: MainAxisSize.min, children: [
            CustomPaint(size: const Size(96, 80), painter: _DashedMark(c.textMuted)),
            const SizedBox(height: VelaSpace.s6),
            Text(title, textAlign: TextAlign.center, style: VelaTypography.h2.copyWith(color: c.textPrimary)),
            const SizedBox(height: VelaSpace.s2),
            Text(text, textAlign: TextAlign.center, style: VelaTypography.body.copyWith(color: c.textSecondary)),
            if (action != null) ...[const SizedBox(height: VelaSpace.s5), action!],
          ]),
        ),
      ),
    );
  }
}

class _DashedMark extends CustomPainter {
  _DashedMark(this.color);
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final p = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2
      ..strokeCap = StrokeCap.round;
    final s = size.width / 52;
    Path tr(Path path) => path.transform(Matrix4.diagonal3Values(s, s, 1).storage);
    final sail = tr(Path()
      ..moveTo(4, 2)
      ..lineTo(25, 46)
      ..lineTo(25, 10)
      ..close());
    _dash(canvas, sail, p);
    final bars = [(31.0, 9.2, 32.6), (36.5, 7.1, 23.2), (42.0, 5.1, 13.7), (47.5, 3.0, 4.3)];
    for (final (x, y, h) in bars) {
      _dash(canvas, tr(Path()..addRRect(RRect.fromRectAndRadius(Rect.fromLTWH(x, y, 4, h), const Radius.circular(2)))), p);
    }
  }

  void _dash(Canvas canvas, Path path, Paint p) {
    for (final m in path.computeMetrics()) {
      for (var d = 0.0; d < m.length; d += 9) {
        canvas.drawPath(m.extractPath(d, math.min(d + 5, m.length)), p);
      }
    }
  }

  @override
  bool shouldRepaint(_DashedMark old) => old.color != color;
}

/// Hiba a betöltéskor, újrapróbálással.
class LoadError extends StatelessWidget {
  const LoadError({super.key, required this.error, required this.onRetry});
  final Object error;
  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final network = error is ApiException && (error as ApiException).isNetwork;
    return Center(
      child: Padding(
        padding: const EdgeInsets.all(40),
        child: Column(mainAxisSize: MainAxisSize.min, children: [
          VelaSvgIcon(network ? VelaIcons.wifiOff : VelaIcons.warning, size: 36, color: c.textMuted),
          const SizedBox(height: VelaSpace.s4),
          Text(network ? 'A szerver nem érhető el.' : 'Nem sikerült betölteni.', style: VelaTypography.titleSm.copyWith(color: c.textPrimary)),
          const SizedBox(height: VelaSpace.s1),
          Text('$error', textAlign: TextAlign.center, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
          const SizedBox(height: VelaSpace.s4),
          OutlinedButton(
            onPressed: onRetry,
            style: OutlinedButton.styleFrom(foregroundColor: c.textPrimary, side: BorderSide(color: c.borderDefault), shape: const StadiumBorder()),
            child: const Text('Újra'),
          ),
        ]),
      ),
    );
  }
}

/// Csillogó vázlat betöltés közben (11-es animáció).
class Shimmer extends StatefulWidget {
  const Shimmer({super.key, required this.child});
  final Widget child;

  @override
  State<Shimmer> createState() => _ShimmerState();
}

class _ShimmerState extends State<Shimmer> with SingleTickerProviderStateMixin {
  late final _c = AnimationController(vsync: this, duration: const Duration(milliseconds: 1400));

  @override
  void initState() {
    super.initState();
    if (!WidgetsBinding.instance.platformDispatcher.accessibilityFeatures.disableAnimations) _c.repeat();
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => AnimatedBuilder(
        animation: _c,
        builder: (context, child) => ShaderMask(
          blendMode: BlendMode.srcATop,
          shaderCallback: (rect) => LinearGradient(
            begin: Alignment(-1 + 3 * _c.value - 1, 0),
            end: Alignment(-1 + 3 * _c.value, 0),
            colors: const [Color(0x00FFFFFF), Color(0x14FFFFFF), Color(0x00FFFFFF)],
          ).createShader(rect),
          child: child,
        ),
        child: widget.child,
      );
}

/// Egy vázlatdoboz.
class SkeletonBox extends StatelessWidget {
  const SkeletonBox({super.key, this.width, this.height = 14, this.radius = 6});
  final double? width;
  final double height;
  final double radius;

  @override
  Widget build(BuildContext context) => Container(
        width: width,
        height: height,
        decoration: BoxDecoration(color: const Color(0x14FFFFFF), borderRadius: BorderRadius.circular(radius)),
      );
}

/// A sor lejátszása „innen”: a lejátszó vezérlőjét adja vissza.
PlayerController playerOf(WidgetRef ref) => ref.read(playerProvider.notifier);

/// „Rendezés: Név szerint ▾” – a választható rendezések menüje.
class SortMenu<T> extends StatelessWidget {
  const SortMenu({super.key, required this.values, required this.selected, required this.label, required this.onSelected});
  final List<T> values;
  final T selected;
  final String Function(T) label;
  final ValueChanged<T> onSelected;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return MenuAnchor(
      style: velaMenuStyle(context),
      menuChildren: [
        for (final v in values)
          MenuItemButton(
            style: velaMenuItemStyle(context),
            leadingIcon: SizedBox(width: 16, child: v == selected ? VelaSvgIcon(VelaIcons.check, size: 14, color: c.actionAccent) : null),
            onPressed: () => onSelected(v),
            child: Text(label(v)),
          ),
      ],
      builder: (context, controller, _) => OutlinedButton(
        onPressed: () => controller.isOpen ? controller.close() : controller.open(),
        style: OutlinedButton.styleFrom(
          foregroundColor: c.textPrimary,
          backgroundColor: const Color(0x4D000000),
          side: BorderSide(color: c.borderSubtle),
          shape: const StadiumBorder(),
          padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s4, vertical: VelaSpace.s3),
        ),
        child: Row(mainAxisSize: MainAxisSize.min, children: [
          Text('Rendezés: ', style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
          Text(label(selected), style: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w600)),
          const SizedBox(width: VelaSpace.s2),
          VelaSvgIcon(VelaIcons.chevronDown, size: 14, color: c.textSecondary),
        ]),
      ),
    );
  }
}
