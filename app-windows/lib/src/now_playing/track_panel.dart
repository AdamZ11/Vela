import 'dart:math' as math;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

import 'signal_popup.dart';

TagTone toneOf(Quality? q) => switch (q) {
      Quality.hiRes => TagTone.hiRes,
      Quality.dsd => TagTone.dsd,
      Quality.cd => TagTone.cd,
      Quality.lossy => TagTone.lossy,
      null => TagTone.neutral,
    };

/// A „Most szól” közepe (W5): a borító, mögüle kicsúszó, forgó lemez; alatta a cím, és egy
/// üveg vezérlősáv (idő, vezérlők, minőség, jelút, kedvenc).
class TrackPanel extends ConsumerWidget {
  const TrackPanel({super.key, required this.item});
  final QueueItem item;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final view = ref.watch(trackViewProvider(item));
    final year = item.track?.year;
    final album = view.album == null ? null : (year == null ? view.album! : '${view.album!} ($year)');
    final subtitle = [view.artist, album].whereType<String>().join(' · ');
    // Az Automix sávjának is kell hely a vezérlők alatt.
    final remote = ref.watch(playerProvider.select((s) => s.remote));
    final reserve = ref.watch(automixSettingsProvider.select((a) => a.on)) || remote != null ? 370 : 300;
    return LayoutBuilder(builder: (context, box) {
      final byHeight = box.maxHeight.isFinite ? box.maxHeight - reserve : 470.0;
      // Kinagyított ablakban a borító, a cím és a vezérlősáv is nő (legfeljebb másfélszeresére).
      final size = math.max(150.0, math.min(700.0, math.min(byHeight, (box.maxWidth - 40) / 1.5)));
      final scale = (size / 470).clamp(1.0, 1.5);
      return Column(mainAxisAlignment: MainAxisAlignment.center, children: [
        Record(item: item, cover: view.cover, size: size),
        const SizedBox(height: 20),
        Text(view.title, maxLines: 1, overflow: TextOverflow.ellipsis, textAlign: TextAlign.center, style: VelaTypography.hero.copyWith(fontSize: 44 * (1 + (scale - 1) / 2), color: c.textPrimary)),
        if (subtitle.isNotEmpty) ...[
          const SizedBox(height: 4),
          Text(subtitle, maxLines: 1, overflow: TextOverflow.ellipsis, textAlign: TextAlign.center, style: VelaTypography.bodyLg.copyWith(fontSize: 17 * (1 + (scale - 1) / 2), color: const Color(0xFFE4E4E7))),
        ],
        const SizedBox(height: 22),
        ConstrainedBox(constraints: BoxConstraints(maxWidth: 820 * scale), child: _ControlBar(item: item)),
        const AutomixStrip(),
        if (remote != null) _RemoteStrip(remote: remote),
      ]);
    });
  }
}

/// A borító és mögötte a lemez. Számváltáskor a lemez visszacsúszik a tokba és az új
/// borítóval jön ki; szünetben megáll. Csökkentett mozgásnál nem forog, nem csúszik.
class Record extends ConsumerStatefulWidget {
  const Record({super.key, required this.item, required this.cover, required this.size});
  final QueueItem item;
  final ImageProvider? cover;
  final double size;

  @override
  ConsumerState<Record> createState() => _RecordState();
}

class _RecordState extends ConsumerState<Record> with TickerProviderStateMixin {
  late final _spin = AnimationController(vsync: this, duration: const Duration(seconds: 4));
  late final _slide = AnimationController(vsync: this, duration: const Duration(milliseconds: 700), reverseDuration: const Duration(milliseconds: 320));
  late ImageProvider? _label = widget.cover;
  late QueueItem _shown = widget.item;

  bool get _reduce => MediaQuery.maybeDisableAnimationsOf(context) ?? false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_reduce) {
      _slide.value = 1;
    } else if (_slide.value == 0 && !_slide.isAnimating) {
      _slide.forward();
    }
  }

  @override
  void didUpdateWidget(Record old) {
    super.didUpdateWidget(old);
    if (widget.item != _shown) {
      _shown = widget.item;
      if (_reduce) {
        setState(() => _label = widget.cover);
      } else {
        _slide.reverse().then((_) {
          if (!mounted) return;
          setState(() => _label = widget.cover);
          _slide.forward();
        });
      }
    } else if (widget.cover != old.cover && !_slide.isAnimating) {
      _label = widget.cover;
    }
  }

  @override
  void dispose() {
    _spin.dispose();
    _slide.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final playing = ref.watch(playerProvider.select((s) => s.playing));
    if (playing && !_reduce) {
      if (!_spin.isAnimating) _spin.repeat();
    } else {
      _spin.stop();
    }
    final glow = ref.watch(queueItemColorProvider(widget.item));
    final size = widget.size;
    final disc = size * 0.894;
    final top = (size - disc) / 2;
    return SizedBox(
      width: size * 1.49,
      height: size,
      child: Stack(clipBehavior: Clip.none, children: [
        AnimatedBuilder(
          animation: _slide,
          builder: (context, child) => Positioned(
            left: (size - disc) / 2 + (size * 0.596 - (size - disc) / 2) * Curves.easeOutCubic.transform(_slide.value),
            top: top,
            child: child!,
          ),
          child: RotationTransition(turns: _spin, child: _Disc(size: disc, label: _label)),
        ),
        Container(
          width: size,
          height: size,
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(8),
            boxShadow: [BoxShadow(color: glow.withValues(alpha: 0.7), blurRadius: 90, offset: const Offset(0, 40), spreadRadius: -10)],
          ),
          child: AnimatedSwitcher(
            duration: VelaMotion.slow,
            child: CoverBox(key: ValueKey(widget.item), image: widget.cover, size: size, radius: 8),
          ),
        ),
      ]),
    );
  }
}

class _Disc extends StatelessWidget {
  const _Disc({required this.size, required this.label});
  final double size;
  final ImageProvider? label;

  @override
  Widget build(BuildContext context) {
    final l = size * 0.34;
    return Container(
      width: size,
      height: size,
      decoration: const BoxDecoration(shape: BoxShape.circle, boxShadow: [BoxShadow(color: Color(0x99000000), blurRadius: 50, offset: Offset(0, 20))]),
      child: CustomPaint(
        painter: _GroovePainter(),
        child: Center(
          child: Stack(alignment: Alignment.center, children: [
            ClipOval(
              child: SizedBox.square(
                dimension: l,
                child: label == null
                    ? const ColoredBox(color: Color(0xFF2A2F3A))
                    : Image(image: label!, fit: BoxFit.cover, gaplessPlayback: true, errorBuilder: (_, _, _) => const ColoredBox(color: Color(0xFF2A2F3A))),
              ),
            ),
            Container(width: size * 0.03, height: size * 0.03, decoration: const BoxDecoration(shape: BoxShape.circle, color: Color(0xFF0A0A0C))),
          ]),
        ),
      ),
    );
  }
}

class _GroovePainter extends CustomPainter {
  @override
  void paint(Canvas canvas, Size size) {
    final c = size.center(Offset.zero);
    final r = size.width / 2;
    canvas.drawCircle(c, r, Paint()..color = const Color(0xFF151515));
    final groove = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.5
      ..color = const Color(0xFF1E1E1E);
    for (var rr = r * 0.33; rr < r - 2; rr += 3) {
      canvas.drawCircle(c, rr, groove);
    }
    canvas.drawCircle(c, r * 0.315, Paint()..color = const Color(0xFF0B0B0B));
    // Fényes sáv: a forgó lemezen látszik, hogy mozog.
    final sheen = Paint()
      ..shader = const SweepGradient(
        colors: [Color(0x00FFFFFF), Color(0x14FFFFFF), Color(0x00FFFFFF), Color(0x00FFFFFF), Color(0x0FFFFFFF), Color(0x00FFFFFF)],
        stops: [0.0, 0.08, 0.18, 0.5, 0.58, 0.68],
      ).createShader(Rect.fromCircle(center: c, radius: r));
    canvas.drawCircle(c, r - 1, sheen);
  }

  @override
  bool shouldRepaint(_GroovePainter old) => false;
}

class _ControlBar extends ConsumerWidget {
  const _ControlBar({required this.item});
  final QueueItem item;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final view = ref.watch(trackViewProvider(item));
    final s = ref.watch(playerProvider);
    final player = ref.read(playerProvider.notifier);
    final source = s.source ?? view.format;
    final duration = s.duration ?? view.duration;
    final (chip, tone) = source != null
        ? (shortResolution(source), toneOf(qualityOf(source)))
        : view.chips.isNotEmpty
            ? view.chips.first
            : ('', TagTone.neutral);
    final track = item.track;
    final favs = track == null ? null : ref.watch(favoritesProvider).value;
    final fav = track != null && (favs?.tracks.contains(track.id) ?? false);
    final highlight = ref.watch(automixSettingsProvider.select((a) => a.on)) ? automixHighlight(s) : null;

    return GlassPanel(
      radius: 26,
      padding: const EdgeInsets.fromLTRB(26, 14, 26, 14),
      child: Column(mainAxisSize: MainAxisSize.min, children: [
        VelaSeekBar(
          position: s.position,
          duration: duration,
          onSeek: s.hasQueue ? player.seek : null,
          timeLabel: formatTime,
          highlight: highlight?.$1,
          highlightStrong: highlight?.$2 ?? false,
        ),
        const SizedBox(height: VelaSpace.s2),
        Row(children: [
          Expanded(
            child: Row(children: [
              if (chip.isNotEmpty) ...[FormatTag(chip, tone: tone), const SizedBox(width: VelaSpace.s2)],
              if (view.chips.any((c) => c.$2 == TagTone.mqa)) ...[const MqaTag(), const SizedBox(width: VelaSpace.s2)],
              const Flexible(child: VerdictChip(color: Color(0xFFD4D4D8))),
            ]),
          ),
          VelaIconButton(icon: VelaIcons.shuffle, label: s.shuffle ? 'Keverés kikapcsolása' : 'Keverés', size: 44, iconSize: 20, active: s.shuffle, onPressed: () => player.setShuffle(!s.shuffle)),
          const SizedBox(width: 18),
          VelaIconButton(icon: VelaIcons.previous, label: 'Előző', size: 48, iconSize: 24, onPressed: player.previous),
          const SizedBox(width: 18),
          VelaPlayButton(playing: s.playing, size: 58, loading: s.loading, onPressed: player.togglePlay),
          const SizedBox(width: 18),
          VelaIconButton(icon: VelaIcons.next, label: 'Következő', size: 48, iconSize: 24, onPressed: player.next),
          const SizedBox(width: 18),
          const VelaIconButton(icon: VelaIcons.repeat, label: 'Ismétlés – hamarosan', size: 44, iconSize: 20),
          Expanded(
            child: Align(
              alignment: Alignment.centerRight,
              child: track == null
                  ? const SizedBox()
                  : VelaIconButton.heart(
                      filled: fav,
                      label: fav ? 'Eltávolítás a kedvencek közül' : 'Kedvencekhez',
                      size: 40,
                      iconSize: 20,
                      onPressed: () => ref.read(favoritesProvider.notifier).toggleTrack(track.id).catchError((Object _) {}),
                    ),
            ),
          ),
        ]),
      ]),
    );
  }
}

/// Az Automix a vezérlősáv alatt: mikor úsztat át a következőbe, átmenet közben a két
/// borító, a haladás és az „Átmenet kihagyása”.
/// Távvezérléskor: hol szól, milyen kimenetre, milyen jelúton.
class _RemoteStrip extends StatelessWidget {
  const _RemoteStrip({required this.remote});
  final RemotePlayback remote;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final details = [?remote.output, ?remote.format].join(' · ');
    return Container(
      margin: const EdgeInsets.only(top: VelaSpace.s3),
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(16),
        color: const Color(0x8C0F0F12),
        border: Border.all(color: c.brandAmber.withValues(alpha: 0.3)),
      ),
      child: Row(mainAxisSize: MainAxisSize.min, children: [
        const ConnectGlyph(size: 18),
        const SizedBox(width: 8),
        Text('Most itt szól: ${remote.name}', style: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w600, color: c.brandAmber)),
        if (details.isNotEmpty) ...[
          const SizedBox(width: VelaSpace.s3),
          Flexible(child: Text(details, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.meta.copyWith(fontFamily: 'JetBrains Mono', color: c.textSecondary))),
        ],
      ]),
    );
  }
}

class AutomixStrip extends ConsumerWidget {
  const AutomixStrip({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final on = ref.watch(automixSettingsProvider.select((a) => a.on));
    final s = ref.watch(playerProvider);
    final active = s.automix.active;
    final next = s.nextTransition;
    final Widget child;
    if (!on || (active == null && next == null)) {
      child = const SizedBox(key: ValueKey('nincs'), height: 0);
    } else if (active != null) {
      final q = s.queue;
      final from = active.from != null && active.from! < q.length ? q[active.from!] : null;
      final to = active.to < q.length ? q[active.to] : null;
      Widget cover(QueueItem? item) => CoverBox(image: item == null ? null : ref.watch(trackViewProvider(item)).cover, size: 44, radius: 6);
      child = Container(
        key: const ValueKey('atmenet'),
        margin: const EdgeInsets.only(top: VelaSpace.s3),
        padding: const EdgeInsets.fromLTRB(14, 10, 10, 10),
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(16),
          color: const Color(0x8C0F0F12),
          border: Border.all(color: c.brandAmber.withValues(alpha: 0.3)),
        ),
        child: Row(children: [
          OverlappingCovers(outgoing: cover(from), incoming: cover(to), size: 44),
          const SizedBox(width: VelaSpace.s4),
          Expanded(
            child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
              Row(children: [
                AutomixGlyph(size: 16, progress: transitionProgress(active, s.position)),
                const SizedBox(width: 6),
                Text('Átúsztatás', style: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
                const SizedBox(width: VelaSpace.s3),
                Flexible(
                  child: Text(transitionProgressText(active, s.position),
                      maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.mono.copyWith(fontSize: 12, color: c.brandAmber)),
                ),
              ]),
              const SizedBox(height: 8),
              TransitionProgressBar(value: transitionProgress(active, s.position)),
            ]),
          ),
          const SizedBox(width: VelaSpace.s4),
          _SkipButton(onPressed: ref.read(playerProvider.notifier).skipTransition),
        ]),
      );
    } else {
      final view = ref.watch(trackViewProvider(s.queue[s.index! + 1]));
      child = Padding(
        key: const ValueKey('kovetkezik'),
        padding: const EdgeInsets.only(top: VelaSpace.s3),
        child: Row(mainAxisAlignment: MainAxisAlignment.center, children: [
          AutomixGlyph(size: 16, muted: false),
          const SizedBox(width: VelaSpace.s2),
          Flexible(
            child: Text.rich(
              TextSpan(children: [
                TextSpan(text: nextTransitionText(s)),
                TextSpan(text: ' · ${view.title}', style: TextStyle(color: c.textSecondary)),
              ]),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: VelaTypography.bodySm.copyWith(color: c.textPrimary),
            ),
          ),
          const SizedBox(width: VelaSpace.s3),
          Text('${(next!.length ?? 0).round()} mp', style: VelaTypography.mono.copyWith(fontSize: 12, color: c.brandAmber)),
        ]),
      );
    }
    return ConstrainedBox(
      constraints: const BoxConstraints(maxWidth: 820),
      child: AnimatedSwitcher(duration: VelaMotion.slow, child: child),
    );
  }
}

class _SkipButton extends StatefulWidget {
  const _SkipButton({required this.onPressed});
  final VoidCallback onPressed;

  @override
  State<_SkipButton> createState() => _SkipButtonState();
}

class _SkipButtonState extends State<_SkipButton> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Tooltip(
      message: 'A kimenő szám elhallgat, a következő innen szól tovább',
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        onEnter: (_) => setState(() => _hover = true),
        onExit: (_) => setState(() => _hover = false),
        child: GestureDetector(
          onTap: widget.onPressed,
          child: AnimatedContainer(
            duration: VelaMotion.fast,
            height: 34,
            padding: const EdgeInsets.symmetric(horizontal: 14),
            alignment: Alignment.center,
            decoration: BoxDecoration(
              borderRadius: BorderRadius.circular(999),
              color: _hover ? const Color(0x24FFFFFF) : const Color(0x14FFFFFF),
              border: Border.all(color: c.borderDefault),
            ),
            child: Row(mainAxisSize: MainAxisSize.min, children: [
              VelaSvgIcon(VelaIcons.next, size: 14, color: c.textPrimary),
              const SizedBox(width: 6),
              Text('Átmenet kihagyása', style: VelaTypography.bodySm.copyWith(color: c.textPrimary)),
            ]),
          ),
        ),
      ),
    );
  }
}
