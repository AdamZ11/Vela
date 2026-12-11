import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

import '../open_files.dart';
import '../player_controller.dart';
import 'track_panel.dart';

/// A képernyő alsó része fülekkel. A „Dalszöveg” és a „Közreműködők” a szerverrel jön.
class NowPlayingTabs extends StatefulWidget {
  const NowPlayingTabs({super.key});

  @override
  State<NowPlayingTabs> createState() => _NowPlayingTabsState();
}

class _NowPlayingTabsState extends State<NowPlayingTabs> {
  var _tab = 0;
  static const _labels = ['Következik', 'Fájl és jelút'];

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        DecoratedBox(
          decoration: BoxDecoration(border: Border(bottom: BorderSide(color: c.borderDefault))),
          child: Row(
            children: [
              for (final (i, label) in _labels.indexed) ...[
                _Tab(label: label, selected: i == _tab, onTap: () => setState(() => _tab = i)),
                const SizedBox(width: 28),
              ],
            ],
          ),
        ),
        const SizedBox(height: VelaSpace.s4),
        AnimatedSwitcher(
          duration: VelaMotion.base,
          child: _tab == 0 ? const UpNextList(key: ValueKey(0)) : const FileDetails(key: ValueKey(1)),
        ),
      ],
    );
  }
}

class _Tab extends StatelessWidget {
  const _Tab({required this.label, required this.selected, required this.onTap});
  final String label;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      child: Semantics(
        selected: selected,
        button: true,
        child: GestureDetector(
          onTap: onTap,
          child: AnimatedContainer(
            duration: VelaMotion.fast,
            padding: const EdgeInsets.symmetric(vertical: 10),
            decoration: BoxDecoration(
              border: Border(bottom: BorderSide(color: selected ? c.textPrimary : Colors.transparent, width: 2)),
            ),
            child: Text(label, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w500, color: selected ? c.textPrimary : c.textSecondary)),
          ),
        ),
      ),
    );
  }
}

/// A sor: a szóló szám kiemelve, kattintásra bármelyikre ugrik.
class UpNextList extends ConsumerWidget {
  const UpNextList({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final (queue, index) = ref.watch(playerProvider.select((s) => (s.queue, s.index)));
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final (i, path) in queue.indexed)
          _QueueRow(
            key: ValueKey('$i$path'),
            position: i,
            path: path,
            current: i == index,
            played: index != null && i < index,
            onTap: () => ref.read(playerProvider.notifier).jump(i),
          ),
      ],
    );
  }
}

class _QueueRow extends ConsumerStatefulWidget {
  const _QueueRow({super.key, required this.position, required this.path, required this.current, required this.played, required this.onTap});
  final int position;
  final String path;
  final bool current;
  final bool played;
  final VoidCallback onTap;

  @override
  ConsumerState<_QueueRow> createState() => _QueueRowState();
}

class _QueueRowState extends ConsumerState<_QueueRow> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final meta = ref.watch(trackMetaProvider(widget.path)).value;
    final format = meta?.format;
    final title = trackTitle(widget.path, meta?.title);
    final sub = [meta?.artist, meta?.album].whereType<String>().join(' · ');
    final fg = widget.current ? c.actionAccentText : (widget.played ? c.textMuted : c.textPrimary);
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: GestureDetector(
        onTap: widget.onTap,
        child: AnimatedContainer(
          duration: VelaMotion.fast,
          padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s3, vertical: VelaSpace.s2),
          decoration: BoxDecoration(
            color: widget.current ? c.borderDefault : (_hover ? c.borderSubtle : Colors.transparent),
            borderRadius: BorderRadius.circular(VelaRadius.control),
          ),
          child: Row(
            children: [
              SizedBox(
                width: 28,
                child: Text('${widget.position + 1}', style: VelaTypography.mono.copyWith(color: c.textMuted)),
              ),
              ClipRRect(
                borderRadius: BorderRadius.circular(VelaRadius.coverSmall),
                child: SizedBox.square(
                  dimension: 40,
                  child: meta?.cover == null
                      ? ColoredBox(color: c.backgroundElevated)
                      : Image.memory(meta!.cover!, cacheWidth: 80, fit: BoxFit.cover, gaplessPlayback: true),
                ),
              ),
              const SizedBox(width: VelaSpace.s3),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(title, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w500, color: fg)),
                    if (sub.isNotEmpty)
                      Text(sub, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.meta.copyWith(color: c.textSecondary)),
                  ],
                ),
              ),
              if (format != null) ...[
                const SizedBox(width: VelaSpace.s3),
                FormatTag(format.label, tone: toneOf(qualityOf(format))),
                const SizedBox(width: VelaSpace.s4),
                SizedBox(
                  width: 56,
                  child: Text(
                    format.durationSecs == null ? '' : formatTime(Duration(milliseconds: (format.durationSecs! * 1000).round())),
                    textAlign: TextAlign.right,
                    style: VelaTypography.mono.copyWith(color: c.textSecondary),
                  ),
                ),
              ] else if (meta != null) ...[
                const SizedBox(width: VelaSpace.s3),
                Text('nem játszható', style: VelaTypography.meta.copyWith(color: c.statusWarning)),
              ],
            ],
          ),
        ),
      ),
    );
  }
}

/// A szóló fájl adatai és a teljes jelút.
class FileDetails extends ConsumerWidget {
  const FileDetails({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final s = ref.watch(playerProvider);
    final path = s.currentPath;
    if (path == null) return const SizedBox();
    final meta = ref.watch(trackMetaProvider(path)).value;
    final source = s.source ?? meta?.format;
    final rows = <(String, String)>[
      ('Fájl', path),
      if (meta != null) ('Méret', formatBytes(meta.fileSize)),
      if (source != null) ('Formátum', sourceLine(source)),
      if (source != null) ('Csatornák', channelsLabel(source.channels)),
      if (s.output != null) ('Kimenet formátuma', transportLine(s.output!)),
      if (s.device != null) ('Eszköz', '${s.device} · kizárólagos mód (WASAPI)'),
      if (s.verdict != null) ('Jelút', s.verdict!.bitPerfect ? 'Bit-perfect – a minták változatlanul jutnak a DAC-ig' : s.verdict!.reasons.join(' · ')),
      if (meta?.year != null) ('Év', '${meta!.year}'),
      if (meta?.track != null) ('Sorszám', [meta!.track, if (meta.disc != null) '${meta.disc}. lemez'].join(' · ')),
    ];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final (k, v) in rows)
          Padding(
            padding: const EdgeInsets.symmetric(vertical: VelaSpace.s2),
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                SizedBox(width: 180, child: Text(k, style: VelaTypography.bodySm.copyWith(color: c.textSecondary))),
                Expanded(child: SelectableText(v, style: VelaTypography.mono.copyWith(color: c.textPrimary, fontSize: 13))),
              ],
            ),
          ),
      ],
    );
  }
}
