import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

import '../library/track_menu.dart';

/// A lejátszási sor panelje nyitva van-e (a lejátszósáv és a Most szól „Sor” gombja).
final queuePanelOpenProvider = NotifierProvider<QueuePanelOpen, bool>(QueuePanelOpen.new);

/// A sor panelje és a nyitó gombjai egy csoport: a gombokra kattintás nem „kívül” kattintás.
const queueTapGroup = #velaSor;

class QueuePanelOpen extends Notifier<bool> {
  @override
  bool build() => false;
  void toggle() => state = !state;
  void close() => state = false;
}

/// Lebegő üvegpanel: „Most szól”, „Következik” (húzással rendezhető), sorrend / véletlen,
/// Automix az átmenetekkel, a sor ürítése visszavonással.
class QueuePanel extends ConsumerWidget {
  const QueuePanel({super.key});

  void _clear(WidgetRef ref) {
    final player = ref.read(playerProvider.notifier);
    final removed = player.clearUpcoming();
    if (removed.isEmpty) return;
    ref.read(toastProvider.notifier).show(
          'A sor kiürült',
          detail: removed.length == 1 ? '1 szám' : '${removed.length} szám',
          action: () => player.restoreUpcoming(removed),
        );
  }

  void _remove(WidgetRef ref, int queueIndex) {
    final player = ref.read(playerProvider.notifier);
    final title = _title(ref, ref.read(playerProvider).queue[queueIndex]);
    final before = player.removeAt(queueIndex);
    ref.read(toastProvider.notifier).show('Eltávolítva a sorból', detail: title, action: () => player.restoreUpcoming(before));
  }

  static String _title(WidgetRef ref, QueueItem item) => ref.read(trackViewProvider(item)).title;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final s = ref.watch(playerProvider);
    final player = ref.read(playerProvider.notifier);
    final close = ref.read(queuePanelOpenProvider.notifier).close;
    final current = s.current;
    final upcoming = s.upcoming;
    final start = s.upcomingStart;
    final upcomingMs = upcoming.fold<int>(0, (sum, q) => sum + (q.track?.durationMs ?? 0));
    final automixOn = ref.watch(automixSettingsProvider.select((a) => a.on));
    // Az átmenet a sor i. és i+1. eleme között (Automixnél; albumon belül nincs mit írni).
    String? transition(int i) {
      if (!automixOn || i + 1 >= s.queue.length) return null;
      final step = s.automix.between(s.queue[i], s.queue[i + 1]);
      return step == null ? null : automixStepLabel(step);
    }
    final currentStep = automixOn && s.index != null && s.index! + 1 < s.queue.length ? s.automix.between(s.queue[s.index!], s.queue[s.index! + 1]) : null;
    final currentFacts = [
      if (currentStep?.fromBpm != null) '${currentStep!.fromBpm!.round()} BPM',
      if (currentStep?.fromKey != null) currentStep!.fromKey!,
    ].join(' · ');

    return CallbackShortcuts(
      bindings: {const SingleActivator(LogicalKeyboardKey.escape): close},
      child: FocusScope(
        autofocus: true,
        child: GlassPanel(
          radius: 24,
          padding: const EdgeInsets.fromLTRB(20, 22, 20, 18),
          tint: const Color(0xD912121A),
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            Row(children: [
              Expanded(child: Text('Lejátszási sor', style: VelaTypography.title.copyWith(fontSize: 18, color: c.textPrimary))),
              VelaIconButton(icon: VelaIcons.trash, label: 'A sor ürítése', size: 34, iconSize: 18, onPressed: upcoming.isEmpty ? null : () => _clear(ref)),
              VelaIconButton(icon: VelaIcons.close, label: 'Bezárás (Esc)', size: 34, iconSize: 18, onPressed: close),
            ]),
            const SizedBox(height: VelaSpace.s4),
            Segmented<bool>(
              options: const [(false, 'Sorrendben'), (true, 'Véletlen')],
              selected: s.shuffle,
              onSelected: player.setShuffle,
            ),
            const SizedBox(height: VelaSpace.s3),
            const _AutomixCard(),
            const SizedBox(height: 20),
            if (current != null) ...[
              Text('MOST SZÓL', style: VelaTypography.labelCaps.copyWith(color: c.textMuted, fontSize: 11)),
              const SizedBox(height: 6),
              Container(
                padding: const EdgeInsets.all(VelaSpace.s2),
                decoration: BoxDecoration(color: const Color(0x14FFFFFF), borderRadius: BorderRadius.circular(12)),
                child: _ItemRow(
                  item: current,
                  cover: 42,
                  trailing: Row(mainAxisSize: MainAxisSize.min, children: [
                    if (currentFacts.isNotEmpty) ...[
                      Text(currentFacts, style: VelaTypography.mono.copyWith(fontSize: 12, color: const Color(0xFFC4B5FD))),
                      const SizedBox(width: VelaSpace.s3),
                    ],
                    PlayingBars(playing: s.playing),
                  ]),
                ),
              ),
              if (transition(s.index!) case final t?) _TransitionLabel(t, active: s.automix.active != null),
              const SizedBox(height: 20),
            ],
            Text(
              upcoming.isEmpty
                  ? 'KÖVETKEZIK'
                  : 'KÖVETKEZIK · ${upcoming.length} szám${upcomingMs > 0 ? ' · ${formatLongDuration(upcomingMs)}' : ''}',
              style: VelaTypography.labelCaps.copyWith(color: c.textMuted, fontSize: 11),
            ),
            const SizedBox(height: 2),
            Expanded(
              child: upcoming.isEmpty
                  ? Padding(
                      padding: const EdgeInsets.only(top: VelaSpace.s4),
                      child: Text(
                        current == null ? 'A sor üres. Egy album vagy dal lejátszásával indul.' : 'Ez az utolsó szám. A „Hozzáadás a sorhoz” ide teszi a következőket.',
                        style: VelaTypography.bodySm.copyWith(color: c.textSecondary),
                      ),
                    )
                  : SingleChildScrollView(
                      child: ReorderList(
                        wholeRow: true,
                        itemCount: upcoming.length,
                        itemKey: (i) => ValueKey((start + i, upcoming[i])),
                        onMove: player.moveUpcoming,
                        itemBuilder: (context, i, handle) => _QueueRow(
                          item: upcoming[i],
                          transition: transition(start + i),
                          handle: handle,
                          onTap: () => player.jump(start + i),
                          onRemove: () => _remove(ref, start + i),
                        ),
                      ),
                    ),
            ),
            if (upcoming.length > 1) ...[
              const SizedBox(height: VelaSpace.s3),
              Text('Húzással rendezhető · Del: eltávolítás', style: VelaTypography.meta.copyWith(color: c.textMuted)),
            ],
          ]),
        ),
      ),
    );
  }
}

/// Egy „következő” sor: kattintásra oda ugrik, Del-re (vagy a menüből) kikerül.
class _QueueRow extends StatefulWidget {
  const _QueueRow({required this.item, required this.handle, required this.onTap, required this.onRemove, this.transition});
  final QueueItem item;

  /// Az Automix-átmenet a következő számra (a sor alatt).
  final String? transition;
  final Widget handle;
  final VoidCallback onTap;
  final VoidCallback onRemove;

  @override
  State<_QueueRow> createState() => _QueueRowState();
}

class _QueueRowState extends State<_QueueRow> {
  final _focus = FocusNode();
  bool _hover = false;

  @override
  void dispose() {
    _focus.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final track = widget.item.track;
    final row = Focus(
      focusNode: _focus,
      onKeyEvent: (_, e) {
        if (e is KeyDownEvent && (e.logicalKey == LogicalKeyboardKey.delete || e.logicalKey == LogicalKeyboardKey.backspace)) {
          widget.onRemove();
          return KeyEventResult.handled;
        }
        if (e is KeyDownEvent && e.logicalKey == LogicalKeyboardKey.enter) {
          widget.onTap();
          return KeyEventResult.handled;
        }
        return KeyEventResult.ignored;
      },
      child: ListenableBuilder(
        listenable: _focus,
        builder: (context, _) => MouseRegion(
          cursor: SystemMouseCursors.click,
          onEnter: (_) => setState(() => _hover = true),
          onExit: (_) => setState(() => _hover = false),
          child: Listener(
            onPointerDown: (_) => _focus.requestFocus(),
            child: GestureDetector(
            onDoubleTap: widget.onTap,
            child: AnimatedContainer(
              duration: VelaMotion.fast,
              height: 58,
              decoration: BoxDecoration(
                color: _focus.hasFocus ? const Color(0x1AFFFFFF) : (_hover ? const Color(0x0DFFFFFF) : Colors.transparent),
                borderRadius: BorderRadius.circular(10),
              ),
              child: Row(children: [widget.handle, Expanded(child: _ItemRow(item: widget.item, cover: 40))]),
            ),
          ),
          ),
        ),
      ),
    );
    return ContextMenuArea(
      target: () => track != null
          ? MenuTarget.track(track, play: widget.onTap, remove: widget.onRemove, removeLabel: 'Eltávolítás a sorból', suggested: widget.item.suggested)
          : MenuTarget(load: () async => const [], play: widget.onTap, remove: widget.onRemove, removeLabel: 'Eltávolítás a sorból'),
      child: widget.transition == null ? row : Column(mainAxisSize: MainAxisSize.min, children: [row, _TransitionLabel(widget.transition!)]),
    );
  }
}

/// Az Automix kártyája a sor tetején: ki/be, az átmenet hossza és a szerver illesztései.
class _AutomixCard extends ConsumerWidget {
  const _AutomixCard();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final settings = ref.watch(automixSettingsProvider);
    final notifier = ref.read(automixSettingsProvider.notifier);
    final view = ref.watch(playerProvider.select((s) => s.automix));
    Widget chip(String label, bool on, TagTone tone) => FormatTag(on ? label : '$label: ki', tone: on ? tone : TagTone.neutral);
    return AnimatedContainer(
      duration: VelaMotion.base,
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(12),
        border: Border.all(color: settings.on ? c.brandAmber.withValues(alpha: 0.3) : c.borderSubtle),
        gradient: settings.on
            ? LinearGradient(begin: Alignment.topLeft, end: Alignment.bottomRight, colors: [c.brandAmber.withValues(alpha: 0.08), c.brandViolet.withValues(alpha: 0.06)])
            : null,
      ),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Row(children: [
          AutomixGlyph(size: 26, muted: !settings.on),
          const SizedBox(width: 10),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text('Automix', style: VelaTypography.body.copyWith(fontSize: 15, fontWeight: FontWeight.w600, color: c.textPrimary)),
              Text('DJ-szerű átmenetek tempó és hangnem szerint', style: VelaTypography.meta.copyWith(color: c.textSecondary)),
            ]),
          ),
          VelaToggle(on: settings.on, label: settings.on ? 'Automix kikapcsolása (Ctrl+A)' : 'Automix bekapcsolása (Ctrl+A)', onChanged: notifier.setOn),
        ]),
        if (settings.on) ...[
          const SizedBox(height: 6),
          Row(children: [
            SizedBox(width: 64, child: Text('Átmenet', style: VelaTypography.bodySm.copyWith(color: c.textSecondary))),
            Expanded(child: AutomixLengthSlider(seconds: settings.length, onChanged: notifier.setLength)),
            SizedBox(width: 40, child: Text('${settings.length} mp', textAlign: TextAlign.right, style: VelaTypography.mono.copyWith(fontSize: 13, color: c.textPrimary))),
          ]),
          if (view.steps.isNotEmpty) ...[
            const SizedBox(height: 4),
            Wrap(spacing: 8, runSpacing: 6, children: [
              chip('Tempóillesztés', view.tempoMatch, TagTone.success),
              chip('Hangnem-illesztés', view.keyMatch, TagTone.success),
              chip('Albumon belül kikapcsol', view.skipAlbums, TagTone.cd),
            ]),
          ],
        ],
      ]),
    );
  }
}

/// Egy átmenet sora két szám között: „8 mp átúsztatás · 92 → 94 BPM · 8A → 9A”.
class _TransitionLabel extends StatelessWidget {
  const _TransitionLabel(this.text, {this.active = false});
  final String text;
  final bool active;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Padding(
      padding: const EdgeInsets.fromLTRB(34, 3, 0, 3),
      child: Row(children: [
        AutomixGlyph(size: 14, muted: !active),
        const SizedBox(width: VelaSpace.s2),
        Expanded(
          child: Text(text, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.mono.copyWith(fontSize: 11, color: active ? c.brandAmber : c.textMuted)),
        ),
      ]),
    );
  }
}

class _ItemRow extends ConsumerWidget {
  const _ItemRow({required this.item, required this.cover, this.trailing});
  final QueueItem item;
  final double cover;
  final Widget? trailing;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final view = ref.watch(trackViewProvider(item));
    final format = view.format;
    final (tag, tone) = format != null
        ? (shortResolution(format), _tone(qualityOf(format)))
        : view.chips.isNotEmpty
            ? view.chips.first
            : ('', TagTone.neutral);
    // Az ajánló számainál az első ok az előadó mellett, a többi a buborékban.
    final reasons = item.suggestion == null ? const <String>[] : reasonLabels(item.suggestion!);
    final reason = reasons.where((r) => r != 'ebből indult').firstOrNull;
    final row = Row(children: [
      ClipRRect(
        borderRadius: BorderRadius.circular(6),
        child: SizedBox.square(
          dimension: cover,
          child: view.cover == null
              ? ColoredBox(color: c.backgroundElevated)
              : Image(image: ResizeImage.resizeIfNeeded(96, null, view.cover!), fit: BoxFit.cover, gaplessPlayback: true, errorBuilder: (_, _, _) => ColoredBox(color: c.backgroundElevated)),
        ),
      ),
      const SizedBox(width: VelaSpace.s3),
      Expanded(
        child: Column(mainAxisAlignment: MainAxisAlignment.center, crossAxisAlignment: CrossAxisAlignment.start, children: [
          Text(view.title, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodySm.copyWith(fontSize: 14, fontWeight: FontWeight.w600, color: c.textPrimary)),
          if (view.artist != null || reason != null)
            Text.rich(
              TextSpan(children: [
                if (view.artist != null) TextSpan(text: view.artist),
                if (reason != null) TextSpan(text: view.artist != null ? '  ·  $reason' : reason, style: TextStyle(color: c.brandAmber.withValues(alpha: 0.85))),
              ]),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: VelaTypography.meta.copyWith(color: c.textSecondary),
            ),
        ]),
      ),
      if (trailing != null) ...[const SizedBox(width: VelaSpace.s2), trailing!, const SizedBox(width: 6)] else ...[
        if (tag.isNotEmpty) ...[const SizedBox(width: VelaSpace.s2), FormatTag(tag, tone: tone)],
        SizedBox(
          width: 44,
          child: Text(view.duration == null ? '' : formatTime(view.duration!), textAlign: TextAlign.right, style: VelaTypography.mono.copyWith(fontSize: 12, color: c.textSecondary)),
        ),
      ],
    ]);
    return reasons.isEmpty ? row : Tooltip(message: 'Javaslat: ${reasons.join(' · ')}', waitDuration: const Duration(milliseconds: 500), child: row);
  }

  static TagTone _tone(Quality q) => switch (q) {
        Quality.hiRes => TagTone.hiRes,
        Quality.dsd => TagTone.dsd,
        Quality.cd => TagTone.cd,
        Quality.lossy => TagTone.lossy,
      };
}
