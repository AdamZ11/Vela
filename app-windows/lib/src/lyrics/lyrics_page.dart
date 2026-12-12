import 'dart:math' as math;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../now_playing/signal_popup.dart';
import '../shell/nav.dart';

/// A dalszöveg nyitása / zárása (a lejátszósáv és a Most szól gombja). Zárva visszalép
/// az előző oldalra.
void toggleLyrics(WidgetRef ref) {
  final nav = ref.read(navProvider.notifier);
  final open = ref.read(navProvider).current is LyricsDest && !ref.read(nowPlayingOpenProvider);
  if (open) {
    ref.read(navProvider).canBack ? nav.back() : nav.go(const HomeDest());
  } else {
    ref.read(nowPlayingOpenProvider.notifier).close();
    nav.go(const LyricsDest());
  }
}

/// A dalszöveg (képernyőterv: Windows app 06): balra a borító, a cím és a minőség, jobbra a
/// szöveg; a fejlécben a forrása, a késleltetés és a betűméret.
class LyricsPage extends ConsumerWidget {
  const LyricsPage({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final item = ref.watch(playerProvider.select((s) => s.current));
    if (item == null) return const _Message('Indíts el egy számot, és itt követheted a szövegét.');
    final track = item.track;
    return LayoutBuilder(
      builder: (context, box) {
        final wide = box.maxWidth >= 860;
        final cover = math.min(340.0, math.max(200.0, box.maxWidth * 0.27));
        return Padding(
          padding: const EdgeInsets.only(bottom: VelaSpace.s4),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (wide) ...[
                Padding(
                  padding: const EdgeInsets.only(left: VelaSpace.s6),
                  child: _NowCard(item: item, cover: cover),
                ),
                const SizedBox(width: 56),
              ],
              Expanded(
                child: track == null
                    ? const _Message('Helyi fájlnál a dalszöveg még nem érhető el – a szerver számainál igen.')
                    : Column(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          _Header(trackId: track.id),
                          const SizedBox(height: VelaSpace.s4),
                          Expanded(
                            child: LyricsView(
                              trackId: track.id,
                              style: const LyricsStyle(size: 30, activeSize: 44, activeLetterSpacing: -0.8, gap: 20),
                              padding: const EdgeInsets.only(right: VelaSpace.s6),
                            ),
                          ),
                        ],
                      ),
              ),
            ],
          ),
        );
      },
    );
  }
}

/// A szóló szám: borító, cím, előadó és album, minőség és jelút.
class _NowCard extends ConsumerWidget {
  const _NowCard({required this.item, required this.cover});
  final QueueItem item;
  final double cover;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final view = ref.watch(trackViewProvider(item));
    final subtitle = [view.artist, view.album].whereType<String>().join(' · ');
    final chip = view.chips.firstOrNull;
    return SizedBox(
      width: cover,
      child: Column(
        mainAxisAlignment: MainAxisAlignment.center,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          CoverBox(image: view.cover, size: cover, radius: VelaRadius.coverLarge, shadow: true),
          const SizedBox(height: VelaSpace.s6),
          Text(
            view.title,
            maxLines: 2,
            overflow: TextOverflow.ellipsis,
            style: VelaTypography.h2.copyWith(fontSize: 30, color: c.textPrimary),
          ),
          if (subtitle.isNotEmpty) ...[
            const SizedBox(height: VelaSpace.s1),
            Text(
              subtitle,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: VelaTypography.bodyLg.copyWith(color: const Color(0xFFE4E4E7)),
            ),
          ],
          const SizedBox(height: VelaSpace.s4),
          Wrap(
            spacing: VelaSpace.s2,
            runSpacing: VelaSpace.s2,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              if (chip != null) FormatTag(chip.$1, tone: chip.$2),
              const VerdictChip(),
            ],
          ),
        ],
      ),
    );
  }
}

class _Header extends ConsumerWidget {
  const _Header({required this.trackId});
  final int trackId;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final lyrics = ref.watch(lyricsProvider(trackId)).value;
    final offset = ref.watch(lyricsOffsetProvider(trackId));
    ref.watch(lyricsScaleProvider);
    final scale = ref.read(lyricsScaleProvider.notifier);
    final delay = ref.read(lyricsOffsetProvider(trackId).notifier);
    final synced = lyrics != null && lyrics.synced && !lyrics.instrumental;
    // Ha szűk a hely, a gombok a cím alá kerülnek.
    return Padding(
      padding: const EdgeInsets.only(right: VelaSpace.s6),
      child: Wrap(
        alignment: WrapAlignment.spaceBetween,
        crossAxisAlignment: WrapCrossAlignment.center,
        runSpacing: VelaSpace.s3,
        spacing: VelaSpace.s4,
        children: [
          SizedBox(
            height: 40,
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                VelaSvgIcon(VelaIcons.lyrics, size: 18, color: c.textSecondary),
                const SizedBox(width: 10),
                Text('Dalszöveg', style: VelaTypography.titleSm.copyWith(fontSize: 16, color: c.textPrimary)),
                if (lyrics != null && lyrics.lines.isNotEmpty) ...[const SizedBox(width: VelaSpace.s3), Flexible(child: FormatTag(lyricsLabel(lyrics)))],
              ],
            ),
          ),
          Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              if (synced) ...[
                Text(offset == 0 ? 'Késleltetés' : 'Késleltetés ${lyricsOffsetLabel(offset)}', style: VelaTypography.mono.copyWith(color: c.textSecondary)),
                const SizedBox(width: VelaSpace.s3),
                _SmallButton(label: '−0,5 s', tooltip: 'A szöveg fél másodperccel korábban', onTap: () => delay.nudge(-LyricsOffsetNotifier.step)),
                const SizedBox(width: VelaSpace.s2),
                _SmallButton(label: '+0,5 s', tooltip: 'A szöveg fél másodperccel később', onTap: () => delay.nudge(LyricsOffsetNotifier.step)),
                const SizedBox(width: VelaSpace.s4),
              ],
              _SmallButton(label: 'A−', tooltip: 'Kisebb betűk', onTap: scale.canShrink ? scale.shrink : null),
              const SizedBox(width: VelaSpace.s2),
              _SmallButton(label: 'A+', tooltip: 'Nagyobb betűk', onTap: scale.canGrow ? scale.grow : null),
            ],
          ),
        ],
      ),
    );
  }
}

/// Kis keretes gomb a fejlécben (−0,5 s, A+).
class _SmallButton extends StatefulWidget {
  const _SmallButton({required this.label, required this.tooltip, this.onTap});
  final String label;
  final String tooltip;
  final VoidCallback? onTap;

  @override
  State<_SmallButton> createState() => _SmallButtonState();
}

class _SmallButtonState extends State<_SmallButton> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final enabled = widget.onTap != null;
    return Tooltip(
      message: widget.tooltip,
      waitDuration: VelaMotion.tooltipDelay,
      child: Semantics(
        button: true,
        enabled: enabled,
        label: widget.tooltip,
        child: MouseRegion(
          cursor: enabled ? SystemMouseCursors.click : SystemMouseCursors.basic,
          onEnter: (_) => setState(() => _hover = true),
          onExit: (_) => setState(() => _hover = false),
          child: GestureDetector(
            onTap: widget.onTap,
            child: AnimatedContainer(
              duration: VelaMotion.fast,
              height: 32,
              padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s3),
              decoration: BoxDecoration(
                color: _hover && enabled ? const Color(0x14FFFFFF) : const Color(0x4D000000),
                borderRadius: BorderRadius.circular(VelaRadius.control),
                border: Border.all(color: const Color(0x2EFFFFFF)),
              ),
              child: Center(
                widthFactor: 1,
                child: Text(
                  widget.label,
                  style: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w600, color: enabled ? c.textPrimary : c.textMuted),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _Message extends StatelessWidget {
  const _Message(this.text);
  final String text;

  @override
  Widget build(BuildContext context) => Center(
    child: Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        VelaSvgIcon(VelaIcons.lyrics, size: 32, color: context.vela.textMuted),
        const SizedBox(height: VelaSpace.s3),
        Text(
          text,
          textAlign: TextAlign.center,
          style: VelaTypography.bodyLg.copyWith(color: context.vela.textSecondary),
        ),
      ],
    ),
  );
}
