import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

import '../open_files.dart';
import '../player_controller.dart';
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
  const TrackPanel({super.key, required this.path});
  final String path;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    return LayoutBuilder(builder: (context, box) {
      final wide = box.maxWidth >= 900;
      final cover = ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 560),
        child: _Cover(path: path),
      );
      final info = _TrackInfo(path: path);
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
  const _Cover({required this.path});
  final String path;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final cover = ref.watch(trackMetaProvider(path)).value?.cover;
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
              : Image.memory(cover, key: ValueKey(path), fit: BoxFit.cover, gaplessPlayback: true, filterQuality: FilterQuality.medium),
        ),
      ),
    );
  }
}

class _TrackInfo extends ConsumerWidget {
  const _TrackInfo({required this.path});
  final String path;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final meta = ref.watch(trackMetaProvider(path)).value;
    final s = ref.watch(playerProvider);
    final player = ref.read(playerProvider.notifier);
    // A motor jelzése a hiteles; amíg nem jött meg, a fájlból olvasott formátum.
    final source = s.source ?? meta?.format;
    final duration = s.duration ?? (meta?.format?.durationSecs).toDuration();

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        Text(
          trackTitle(path, meta?.title),
          maxLines: 2,
          overflow: TextOverflow.ellipsis,
          style: VelaTypography.hero.copyWith(color: c.textPrimary),
        ),
        if (meta?.artist != null) ...[
          const SizedBox(height: VelaSpace.s2),
          Text(meta!.artist!, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.titleSm.copyWith(fontWeight: FontWeight.w400, color: const Color(0xFFD4D4D8))),
        ],
        const SizedBox(height: 22),
        if (source != null)
          Wrap(
            spacing: VelaSpace.s2,
            runSpacing: VelaSpace.s2,
            children: [for (final chip in sourceChips(source)) FormatTag(chip.text, tone: toneOf(chip.quality))],
          ),
        const SizedBox(height: 22),
        _SignalPath(source: source, state: s),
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
  const _SignalPath({required this.source, required this.state});
  final SourceFormat? source;
  final PlayerViewState state;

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
        SignalStep('Kimenet', device == null ? '–' : outputLine(shortDeviceName(device))),
      ],
    );
  }

  static Color _accent(BuildContext context, Quality q) => switch (q) {
        Quality.hiRes => context.vela.qualityHires,
        Quality.cd => context.vela.qualityCd,
        _ => context.vela.qualityDsd,
      };
}

extension on double? {
  Duration? toDuration() => this == null ? null : Duration(microseconds: (this! * 1e6).round());
}
