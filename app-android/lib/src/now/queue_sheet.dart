/// Lejátszási sor (U4) alsó lapon: Sorrendben/Véletlen, „Most szól”, „Következik · N szám”;
/// fogantyúval átrendezhető, elhúzva eltávolítható (visszavonással).
library;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../actions/track_sheet.dart';
import '../settings/automix_page.dart';
import '../widgets.dart';

Future<void> showQueueSheet(BuildContext context) => showVelaSheet<void>(
      context,
      builder: (context) => SizedBox(height: MediaQuery.sizeOf(context).height * 0.82, child: const QueueView()),
    );

class QueueView extends ConsumerWidget {
  const QueueView({super.key});

  void _remove(WidgetRef ref, int queueIndex, String title) {
    final player = ref.read(playerProvider.notifier);
    final before = player.removeAt(queueIndex);
    ref.read(toastProvider.notifier).show('Eltávolítva a sorból', detail: title, actionLabel: 'Visszavonás', action: () => player.restoreUpcoming(before));
  }

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final s = ref.watch(playerProvider);
    final player = ref.read(playerProvider.notifier);
    final current = s.current;
    final upcoming = s.upcoming;
    final base = (s.index ?? -1) + 1;
    final automixOn = ref.watch(automixSettingsProvider.select((a) => a.on));
    // Az Automix-átmenet a sor i. és i+1. eleme között (albumon belül nincs mit írni).
    String? transition(int i) {
      if (!automixOn || i + 1 >= s.queue.length) return null;
      final step = s.automix.between(s.queue[i], s.queue[i + 1]);
      return step == null ? null : automixStepLabel(step);
    }
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Padding(
        padding: const EdgeInsets.fromLTRB(pageMargin, 0, pageMargin, 6),
        child: Row(children: [
          Expanded(child: Text('Lejátszási sor', style: VelaTypography.title.copyWith(fontSize: 20, color: c.textPrimary))),
          if (upcoming.isNotEmpty)
            TextButton(
              onPressed: () {
                final before = player.clearUpcoming();
                ref.read(toastProvider.notifier).show('A sor kiürítve', actionLabel: 'Visszavonás', action: () => player.restoreUpcoming(before));
              },
              child: Text('Törlés', style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
            ),
        ]),
      ),
      Padding(
        padding: const EdgeInsets.symmetric(horizontal: pageMargin),
        child: Segmented<bool>(
          options: const [(false, 'Sorrendben'), (true, 'Véletlen')],
          selected: s.shuffle,
          onSelected: player.setShuffle,
        ),
      ),
      const Padding(padding: EdgeInsets.fromLTRB(pageMargin, 12, pageMargin, 0), child: AutomixCard()),
      if (current != null) ...[
        const SmallCaps('Most szól'),
        _QueueRow(item: current, playing: s.playing, current: true),
        if (transition(s.index!) case final t?) TransitionLine(t, active: s.automix.active != null),
      ],
      SmallCaps(upcoming.isEmpty ? 'Következik' : 'Következik · ${upcoming.length} szám'),
      if (upcoming.isEmpty)
        Padding(
          padding: const EdgeInsets.fromLTRB(pageMargin, 8, pageMargin, 0),
          child: Text('A sor végére értél. Egy szám „⋯” menüjéből tehetsz ide újakat.', style: VelaTypography.body.copyWith(color: c.textSecondary)),
        ),
      Expanded(
        child: ReorderList(
          itemCount: upcoming.length,
          itemKey: (i) => ValueKey('${upcoming[i].location}#${base + i}'),
          onMove: player.moveUpcoming,
          itemBuilder: (context, i, handle) {
            final item = upcoming[i];
            final title = item.track?.title ?? trackTitle(item.location, null);
            return Dismissible(
              key: ValueKey('d-${item.location}#${base + i}'),
              direction: DismissDirection.endToStart,
              onDismissed: (_) => _remove(ref, base + i, title),
              background: Container(
                color: c.statusDanger,
                alignment: Alignment.centerRight,
                padding: const EdgeInsets.only(right: 24),
                child: Row(mainAxisSize: MainAxisSize.min, children: [
                  const VelaSvgIcon(VelaIcons.trash, size: 18, color: Colors.white),
                  const SizedBox(width: 8),
                  Text('Eltávolítás', style: VelaTypography.body.copyWith(color: Colors.white, fontWeight: FontWeight.w600)),
                ]),
              ),
              child: GestureDetector(
                onTap: () => player.jump(base + i),
                onLongPress: item.track == null
                    ? null
                    : () => showTrackSheet(context, ref, TrackTarget.track(item.track!, remove: () => _remove(ref, base + i, title), removeLabel: 'Eltávolítás a sorból', suggested: item.suggested)),
                child: switch (transition(base + i)) {
                  final t? => Column(mainAxisSize: MainAxisSize.min, children: [_QueueRow(item: item, handle: handle), TransitionLine(t)]),
                  null => _QueueRow(item: item, handle: handle),
                },
              ),
            );
          },
        ),
      ),
    ]);
  }
}

class _QueueRow extends ConsumerWidget {
  const _QueueRow({required this.item, this.handle, this.current = false, this.playing = false});
  final QueueItem item;
  final Widget? handle;
  final bool current;
  final bool playing;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final t = item.track;
    final view = t == null ? ref.watch(trackViewProvider(item)) : null;
    // Az ajánló számainál az első ok (pl. „hasonló tempó”) az előadó mellett.
    final reason = item.suggestion == null ? null : reasonLabels(item.suggestion!).where((r) => r != 'ebből indult').firstOrNull;
    return Container(
      height: 62,
      color: current ? const Color(0x14FFFFFF) : const Color(0x00000000),
      padding: const EdgeInsets.only(left: pageMargin, right: 8),
      child: Row(children: [
        if (t != null) Cover(t.cover, size: 44, radius: 8) else CoverBox(image: view?.cover, size: 44, radius: 8),
        const SizedBox(width: 12),
        Expanded(
          child: Column(mainAxisAlignment: MainAxisAlignment.center, crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(t?.title ?? view!.title,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: VelaTypography.body.copyWith(fontWeight: FontWeight.w500, color: current ? c.actionAccentText : c.textPrimary)),
            Text.rich(
              TextSpan(children: [
                TextSpan(text: t?.shownArtist ?? view?.artist ?? ''),
                if (reason != null) TextSpan(text: '  ·  $reason', style: TextStyle(color: c.brandAmber.withValues(alpha: 0.85))),
              ]),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: VelaTypography.bodySm.copyWith(color: c.textSecondary),
            ),
          ]),
        ),
        if (current) Padding(padding: const EdgeInsets.only(right: 14), child: PlayingBars(playing: playing)),
        if (t != null && !current) Padding(padding: const EdgeInsets.only(right: 4), child: QualityTag(t)),
        if (handle != null) Semantics(label: 'Áthelyezés', child: Padding(padding: const EdgeInsets.all(8), child: handle)),
      ]),
    );
  }
}
