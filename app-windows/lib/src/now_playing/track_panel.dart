import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

import '../player_controller.dart';
import '../settings.dart';
import '../track_view.dart';
import 'top_bar.dart';

TagTone toneOf(Quality? q) => switch (q) {
      Quality.hiRes => TagTone.hiRes,
      Quality.dsd => TagTone.dsd,
      Quality.cd => TagTone.cd,
      Quality.lossy => TagTone.lossy,
      null => TagTone.neutral,
    };

/// A borító és mellette a szám: cím, előadó, formátum, jelút, folyamatjelző, vezérlők.
class TrackPanel extends ConsumerWidget {
  const TrackPanel({super.key, required this.item});
  final QueueItem item;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    return LayoutBuilder(builder: (context, box) {
      final wide = box.maxWidth >= 900;
      final cover = ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 560),
        child: _Cover(item: item),
      );
      final info = _TrackInfo(item: item);
      if (!wide) {
        return Column(children: [cover, const SizedBox(height: VelaSpace.s8), info]);
      }
      return Row(
        crossAxisAlignment: CrossAxisAlignment.center,
        children: [
          Flexible(flex: 10, child: cover),
          const SizedBox(width: 56),
          Expanded(flex: 11, child: info),
        ],
      );
    });
  }
}

class _Cover extends ConsumerWidget {
  const _Cover({required this.item});
  final QueueItem item;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final cover = ref.watch(trackViewProvider(item)).cover;
    return AspectRatio(
      aspectRatio: 1,
      child: Container(
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(VelaRadius.coverLarge),
          boxShadow: VelaElevation.hero,
          gradient: const LinearGradient(
            begin: Alignment.topLeft,
            end: Alignment.bottomRight,
            colors: [Color(0xFF12324F), Color(0xFF071624)],
          ),
        ),
        clipBehavior: Clip.antiAlias,
        child: AnimatedSwitcher(
          duration: VelaMotion.slow,
          child: cover == null
              ? Center(
                  key: const ValueKey('nincs'),
                  child: VelaSvgIcon(VelaIcons.file, size: 64, color: Colors.white.withValues(alpha: 0.25)),
                )
              : Image(
                  image: cover,
                  key: ValueKey(item),
                  fit: BoxFit.cover,
                  gaplessPlayback: true,
                  filterQuality: FilterQuality.medium,
                  errorBuilder: (_, _, _) => const SizedBox(),
                ),
        ),
      ),
    );
  }
}

class _TrackInfo extends ConsumerWidget {
  const _TrackInfo({required this.item});
  final QueueItem item;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final view = ref.watch(trackViewProvider(item));
    final s = ref.watch(playerProvider);
    final player = ref.read(playerProvider.notifier);
    // A motor jelzése a hiteles; amíg nem jött meg, a fájlból (vagy a szerverről) olvasott formátum.
    final source = s.source ?? view.format;
    final duration = s.duration ?? view.duration;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        Text(
          view.title,
          maxLines: 2,
          overflow: TextOverflow.ellipsis,
          style: VelaTypography.hero.copyWith(color: c.textPrimary),
        ),
        if (view.artist != null) ...[
          const SizedBox(height: VelaSpace.s2),
          Text(view.artist!, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.titleSm.copyWith(fontWeight: FontWeight.w400, color: const Color(0xFFD4D4D8))),
        ],
        const SizedBox(height: 22),
        if (source != null)
          Wrap(
            spacing: VelaSpace.s2,
            runSpacing: VelaSpace.s2,
            children: [for (final chip in sourceChips(source)) FormatTag(chip.text, tone: toneOf(chip.quality))],
          )
        else if (view.chips.isNotEmpty)
          Wrap(
            spacing: VelaSpace.s2,
            runSpacing: VelaSpace.s2,
            children: [for (final (text, tone) in view.chips) FormatTag(text, tone: tone)],
          ),
        const SizedBox(height: 22),
        _SignalPath(source: source, state: s, asio: ref.watch(outputSettingsProvider.select((o) => o.asio))),
        const SizedBox(height: 22),
        VelaSeekBar(position: s.position, duration: duration, onSeek: s.hasQueue ? player.seek : null, timeLabel: formatTime),
        const SizedBox(height: VelaSpace.s3),
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceBetween,
          children: [
            const VelaIconButton(icon: VelaIcons.shuffle, label: 'Keverés – hamarosan'),
            VelaIconButton(icon: VelaIcons.previous, label: 'Előző', iconSize: 26, onPressed: player.previous),
            VelaPlayButton(playing: s.playing, onPressed: player.togglePlay),
            VelaIconButton(icon: VelaIcons.next, label: 'Következő', iconSize: 26, onPressed: player.next),
            const VelaIconButton(icon: VelaIcons.repeat, label: 'Ismétlés – hamarosan'),
          ],
        ),
      ],
    );
  }
}

class _SignalPath extends StatelessWidget {
  const _SignalPath({required this.source, required this.state, required this.asio});
  final SourceFormat? source;
  final PlayerViewState state;

  /// ASIO-meghajtón szól (különben WASAPI kizárólagos mód).
  final bool asio;

  @override
  Widget build(BuildContext context) {
    final source = this.source;
    final output = state.output;
    final verdict = state.verdict;
    final device = state.device;
    final (bitPerfect, status) = switch ((state.outputError, verdict)) {
      (final String _, _) => (false, 'Kimeneti hiba'),
      (null, final PathVerdict v) => (v.bitPerfect, v.chipText),
      _ => (false, 'Megnyitás…'),
    };
    return SignalPathPanel(
      bitPerfect: bitPerfect,
      statusText: status,
      accent: source == null ? null : _accent(context, qualityOf(source)),
      steps: [
        SignalStep('Forrás', source == null ? '–' : sourceLine(source)),
        SignalStep('Lejátszó', source == null ? '–' : decoderLine(source)),
        SignalStep('Átvitel', output == null ? '–' : transportLine(output)),
        SignalStep('Kimenet', device == null ? '–' : outputLine(shortDeviceName(device), asio: asio)),
      ],
    );
  }

  static Color _accent(BuildContext context, Quality q) => switch (q) {
        Quality.hiRes => context.vela.qualityHires,
        Quality.cd => context.vela.qualityCd,
        _ => context.vela.qualityDsd,
      };
}
