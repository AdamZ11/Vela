/// Dalszöveg (képernyőterv: mobil app 07): teljes képernyő a Most szól fölött; fent a szám,
/// alatta a szöveg (az aktuális sor nagy és kitöltődik), alul a tekerősáv és a vezérlők.
library;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../widgets.dart';
import 'now_playing.dart';

/// A dalszöveg megnyitása (a Most szól fölé úszik be).
void openLyrics(BuildContext context) => Navigator.of(context, rootNavigator: true).push(
  PageRouteBuilder<void>(
    transitionDuration: VelaMotion.slow,
    reverseTransitionDuration: VelaMotion.base,
    pageBuilder: (_, _, _) => const LyricsPage(),
    transitionsBuilder: (_, a, _, child) => FadeTransition(
      opacity: CurvedAnimation(parent: a, curve: VelaMotion.standard),
      child: child,
    ),
  ),
);

class LyricsPage extends ConsumerWidget {
  const LyricsPage({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final s = ref.watch(playerProvider);
    final item = s.current;
    final track = item?.track;
    if (item == null || track == null) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (context.mounted) Navigator.of(context).maybePop();
      });
      return const ColoredBox(color: Color(0xFF060609));
    }
    final view = ref.watch(trackViewProvider(item));
    final lyrics = ref.watch(lyricsProvider(track.id)).value;
    final player = ref.read(playerProvider.notifier);
    void close() => Navigator.of(context).maybePop();

    return Scaffold(
      backgroundColor: const Color(0xFF060609),
      body: Stack(
        fit: StackFit.expand,
        children: [
          NowBackground(item: item),
          SafeArea(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                SizedBox(
                  height: 64,
                  child: Row(
                    children: [
                      const SizedBox(width: 6),
                      TopIcon(VelaIcons.chevronDown, tooltip: 'Bezárás', onPressed: close),
                      const SizedBox(width: 6),
                      CoverBox(image: view.cover, size: 40),
                      const SizedBox(width: 12),
                      Expanded(
                        child: Column(
                          mainAxisAlignment: MainAxisAlignment.center,
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Text(
                              view.title,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary),
                            ),
                            if (view.artist != null)
                              Text(
                                view.artist!,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: VelaTypography.bodySm.copyWith(color: c.textSecondary),
                              ),
                          ],
                        ),
                      ),
                      TopIcon(VelaIcons.more, tooltip: 'Dalszöveg beállításai', onPressed: () => showLyricsOptions(context, track.id)),
                      const SizedBox(width: 6),
                    ],
                  ),
                ),
                if (lyrics != null && lyrics.lines.isNotEmpty)
                  Padding(
                    padding: const EdgeInsets.fromLTRB(pageMargin, 2, pageMargin, 0),
                    child: Row(
                      children: [
                        VelaSvgIcon(VelaIcons.lyrics, size: 18, color: c.textSecondary),
                        const SizedBox(width: 10),
                        FormatTag(lyricsLabel(lyrics, withSource: false)),
                      ],
                    ),
                  ),
                Expanded(
                  child: LyricsView(
                    trackId: track.id,
                    style: const LyricsStyle(size: 26, activeSize: 34, weight: FontWeight.w700, activeWeight: FontWeight.w800, gap: 18),
                    padding: const EdgeInsets.symmetric(horizontal: pageMargin),
                  ),
                ),
                Padding(
                  padding: const EdgeInsets.symmetric(horizontal: pageMargin),
                  child: VelaSeekBar(position: s.position, duration: s.duration ?? view.duration, onSeek: player.seek),
                ),
                const SizedBox(height: 8),
                Row(
                  mainAxisAlignment: MainAxisAlignment.center,
                  children: [
                    VelaIconButton(icon: VelaIcons.previous, label: 'Előző', size: 56, iconSize: 30, onPressed: player.previous),
                    const SizedBox(width: 28),
                    VelaPlayButton(playing: s.playing, size: 66, onPressed: player.togglePlay),
                    const SizedBox(width: 28),
                    VelaIconButton(icon: VelaIcons.next, label: 'Következő', size: 56, iconSize: 30, onPressed: player.next),
                  ],
                ),
                const SizedBox(height: 16),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

/// A dalszöveg beállításai: forrás, késleltetés (számonként), betűméret.
Future<void> showLyricsOptions(BuildContext context, int trackId) => showVelaSheet<void>(context, builder: (context) => _LyricsOptions(trackId: trackId));

class _LyricsOptions extends ConsumerWidget {
  const _LyricsOptions({required this.trackId});
  final int trackId;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final lyrics = ref.watch(lyricsProvider(trackId)).value;
    final offset = ref.watch(lyricsOffsetProvider(trackId));
    final scale = ref.watch(lyricsScaleProvider);
    final delay = ref.read(lyricsOffsetProvider(trackId).notifier);
    final size = ref.read(lyricsScaleProvider.notifier);
    final synced = lyrics != null && lyrics.synced && !lyrics.instrumental;

    Widget row(String label, String value, List<Widget> buttons) => Padding(
      padding: const EdgeInsets.symmetric(vertical: 8),
      child: Row(
        children: [
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  label,
                  style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary),
                ),
                Text(value, style: VelaTypography.mono.copyWith(color: c.textSecondary)),
              ],
            ),
          ),
          ...buttons,
        ],
      ),
    );

    return Padding(
      padding: const EdgeInsets.fromLTRB(pageMargin, 0, pageMargin, 16),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text('Dalszöveg', style: VelaTypography.title.copyWith(color: c.textPrimary)),
          if (lyrics != null) ...[const SizedBox(height: 4), Text(lyricsLabel(lyrics), style: VelaTypography.bodySm.copyWith(color: c.textSecondary))],
          const SizedBox(height: 12),
          if (synced)
            row('Késleltetés', lyricsOffsetLabel(offset), [
              _RoundButton(label: '−0,5 s', tooltip: 'A szöveg fél másodperccel korábban', onTap: () => delay.nudge(-LyricsOffsetNotifier.step)),
              const SizedBox(width: 8),
              _RoundButton(label: '+0,5 s', tooltip: 'A szöveg fél másodperccel később', onTap: () => delay.nudge(LyricsOffsetNotifier.step)),
            ]),
          row('Betűméret', '${(scale * 100).round()}%', [
            _RoundButton(label: 'A−', tooltip: 'Kisebb betűk', onTap: size.canShrink ? size.shrink : null),
            const SizedBox(width: 8),
            _RoundButton(label: 'A+', tooltip: 'Nagyobb betűk', onTap: size.canGrow ? size.grow : null),
          ]),
        ],
      ),
    );
  }
}

class _RoundButton extends StatelessWidget {
  const _RoundButton({required this.label, required this.tooltip, this.onTap});
  final String label;
  final String tooltip;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Tooltip(
      message: tooltip,
      child: Material(
        color: const Color(0x14FFFFFF),
        shape: const StadiumBorder(side: BorderSide(color: Color(0x2EFFFFFF))),
        child: InkWell(
          customBorder: const StadiumBorder(),
          onTap: onTap,
          child: Container(
            height: 44,
            constraints: const BoxConstraints(minWidth: 56),
            padding: const EdgeInsets.symmetric(horizontal: 14),
            alignment: Alignment.center,
            child: Text(
              label,
              style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: onTap == null ? c.textMuted : c.textPrimary),
            ),
          ),
        ),
      ),
    );
  }
}
