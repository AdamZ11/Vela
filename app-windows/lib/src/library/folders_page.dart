import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_engine/vela_engine.dart' show formatBytes;
import 'package:vela_ui/vela_ui.dart';

import '../player_controller.dart';
import '../server/session.dart';
import '../shell/nav.dart';
import '../track_view.dart';
import '../ui/widgets.dart';
import 'data.dart';
import 'track_menu.dart';
import 'widgets.dart';

/// Egy mappa (és az almappái) összes számának lejátszása.
Future<void> playFolder(WidgetRef ref, String path, String name, {bool shuffle = false}) async {
  try {
    final tracks = await ref.read(apiProvider).folderTracks(path);
    if (tracks.isEmpty) {
      ref.read(toastProvider.notifier).show('Ebben a mappában nincs lejátszható szám', tone: ToastTone.info);
      return;
    }
    ref.read(playerProvider.notifier).playTracks(tracks, from: PlayingFrom(name, 'mappa'), shuffle: shuffle);
  } catch (e) {
    ref.read(toastProvider.notifier).show('A mappa nem játszható', detail: e is ApiException ? e.message : '$e', tone: ToastTone.error);
  }
}

/// Mappák: a figyelt mappák, bennük az almappák (számmal, minőséggel, mérettel) és a fájlok.
class FoldersPage extends ConsumerWidget {
  const FoldersPage({super.key, required this.dest});
  final FoldersDest dest;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final result = ref.watch(browseProvider(dest.path));
    return switch (result) {
      AsyncValue(:final value?) => _Folder(result: value),
      AsyncError(:final error) => LoadError(error: error, onRetry: () => ref.invalidate(browseProvider(dest.path))),
      _ => const Center(child: SizedBox.square(dimension: 24, child: CircularProgressIndicator(strokeWidth: 2))),
    };
  }
}

class _Folder extends ConsumerWidget {
  const _Folder({required this.result});
  final BrowseResult result;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final nav = ref.read(navProvider.notifier);
    final path = result.path;
    final name = result.breadcrumbs.isEmpty ? 'Mappák' : result.breadcrumbs.last.name;
    final count = path == null
        ? '${result.folders.length} figyelt mappa'
        : [
            '${result.folders.length} almappa',
            if (result.tracks.isNotEmpty) '${result.tracks.length} fájl',
          ].join(' · ');
    final from = PlayingFrom(name, 'mappa');
    void playHere(int start) => ref.read(playerProvider.notifier).playTracks(result.tracks, start: start, from: from);

    final rows = <Widget>[
      if (path != null)
        _Row(
          icon: VelaIcons.chevronUp,
          title: '..',
          subtitle: result.parent == null ? 'Vissza a figyelt mappákhoz' : 'Vissza: ${result.parent}',
          onOpen: () => nav.go(FoldersDest(result.parent)),
        ),
      for (final f in result.folders)
        ContextMenuArea(
          target: () => MenuTarget(load: () => ref.read(apiProvider).folderTracks(f.path), from: PlayingFrom(f.name, 'mappa')),
          child: _Row(
            icon: VelaIcons.folder,
            title: f.name,
            subtitle: f.trackCount == 0 ? 'Nincs benne zene' : '${f.trackCount} szám',
            tag: f.format == null ? null : FormatTag(f.format!, tone: toneOfServer(f.quality ?? Quality.cd)),
            size: f.totalBytes > 0 ? formatBytes(f.totalBytes) : null,
            onOpen: () => nav.go(FoldersDest(f.path)),
            onPlay: f.trackCount == 0 ? null : () => playFolder(ref, f.path, f.name),
          ),
        ),
      if (result.tracks.isNotEmpty) ...[
        Padding(
          padding: const EdgeInsets.fromLTRB(14, 14, 14, 4),
          child: Text('FÁJLOK EBBEN A MAPPÁBAN', style: VelaTypography.labelCaps.copyWith(color: c.textMuted)),
        ),
        for (final (i, t) in result.tracks.indexed)
          ContextMenuArea(
            target: () => MenuTarget.track(t, play: () => playHere(i), from: from),
            child: _Row(
              icon: VelaIcons.music,
              iconColor: c.textSecondary,
              title: t.fileName,
              mono: true,
              subtitle: [t.codecLabel, t.title].where((s) => s.isNotEmpty).join(' · '),
              tag: FormatTag(t.resolution, tone: toneOfServer(t.quality)),
              size: formatBytes(t.fileSize),
              onOpen: () => playHere(i),
              onPlay: () => playHere(i),
            ),
          ),
      ],
    ];

    return ListView(padding: const EdgeInsets.only(bottom: VelaSpace.s8), children: [
      PageTitle(
        name,
        count: count,
        trailing: path == null
            ? null
            : FilledButton.icon(
                onPressed: () => playFolder(ref, path, name),
                style: FilledButton.styleFrom(
                  backgroundColor: c.actionPrimary,
                  foregroundColor: c.actionOnPrimary,
                  shape: const StadiumBorder(),
                  padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s5, vertical: VelaSpace.s3),
                ),
                icon: VelaSvgIcon(VelaIcons.play, size: 14, color: c.actionOnPrimary),
                label: Text('Mappa lejátszása', style: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w600)),
              ),
      ),
      const SizedBox(height: VelaSpace.s4),
      _Crumbs(result: result),
      const SizedBox(height: VelaSpace.s4),
      if (rows.isEmpty)
        const EmptyNote(title: 'Nincs figyelt mappa', text: 'Zenemappát a webes adminban lehet hozzáadni.')
      else
        GlassPanel(padding: const EdgeInsets.all(VelaSpace.s2), child: Column(children: rows)),
    ]);
  }
}

class _Crumbs extends ConsumerWidget {
  const _Crumbs({required this.result});
  final BrowseResult result;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final nav = ref.read(navProvider.notifier);
    final crumbs = result.breadcrumbs;
    Widget link(String text, VoidCallback? onTap, {bool last = false, bool mono = false}) => MouseRegion(
          cursor: onTap == null ? SystemMouseCursors.basic : SystemMouseCursors.click,
          child: GestureDetector(
            onTap: onTap,
            child: Text(
              text,
              style: (mono ? VelaTypography.mono.copyWith(fontSize: 13) : VelaTypography.body).copyWith(
                color: last ? c.textPrimary : c.textSecondary,
                fontWeight: last ? FontWeight.w600 : FontWeight.w400,
              ),
            ),
          ),
        );
    return Wrap(crossAxisAlignment: WrapCrossAlignment.center, spacing: VelaSpace.s2, runSpacing: VelaSpace.s1, children: [
      VelaSvgIcon(VelaIcons.folder, size: 16, color: c.brandAmber),
      link('Zenetár', crumbs.isEmpty ? null : () => nav.go(const FoldersDest()), last: crumbs.isEmpty),
      for (final (i, cr) in crumbs.indexed) ...[
        VelaSvgIcon(VelaIcons.chevronRight, size: 14, color: c.textMuted),
        link(cr.name, i == crumbs.length - 1 ? null : () => nav.go(FoldersDest(cr.path)), last: i == crumbs.length - 1, mono: i == 0),
      ],
    ]);
  }
}

/// Egy mappa vagy fájl sora: ikon, név és alcím, minőség, méret, lejátszás.
class _Row extends StatefulWidget {
  const _Row({
    required this.icon,
    required this.title,
    required this.subtitle,
    required this.onOpen,
    this.iconColor,
    this.tag,
    this.size,
    this.onPlay,
    this.mono = false,
  });
  final VelaIcons icon;
  final Color? iconColor;
  final String title;
  final String subtitle;
  final Widget? tag;
  final String? size;
  final VoidCallback onOpen;
  final VoidCallback? onPlay;
  final bool mono;

  @override
  State<_Row> createState() => _RowState();
}

class _RowState extends State<_Row> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: Semantics(
        button: true,
        label: '${widget.title}, ${widget.subtitle}',
        child: GestureDetector(
          onTap: widget.onOpen,
          child: AnimatedContainer(
            duration: VelaMotion.fast,
            height: 58,
            padding: const EdgeInsets.symmetric(horizontal: 14),
            decoration: BoxDecoration(color: _hover ? const Color(0x0FFFFFFF) : Colors.transparent, borderRadius: BorderRadius.circular(10)),
            child: Row(children: [
              Container(
                width: 40,
                height: 40,
                decoration: BoxDecoration(color: const Color(0x0FFFFFFF), borderRadius: BorderRadius.circular(9)),
                alignment: Alignment.center,
                child: VelaSvgIcon(widget.icon, size: 18, color: widget.iconColor ?? c.brandAmber),
              ),
              const SizedBox(width: 14),
              Expanded(
                child: Column(mainAxisAlignment: MainAxisAlignment.center, crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Text(
                    widget.title,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: (widget.mono ? VelaTypography.mono.copyWith(fontSize: 13.5) : VelaTypography.body).copyWith(fontWeight: FontWeight.w500, color: c.textPrimary),
                  ),
                  Text(widget.subtitle, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.meta.copyWith(color: c.textSecondary)),
                ]),
              ),
              const SizedBox(width: 14),
              SizedBox(width: 200, child: Align(alignment: Alignment.centerLeft, child: widget.tag)),
              SizedBox(width: 110, child: Text(widget.size ?? '', textAlign: TextAlign.right, style: VelaTypography.mono.copyWith(fontSize: 12.5, color: c.textSecondary))),
              const SizedBox(width: 14),
              SizedBox(
                width: 36,
                child: widget.onPlay == null
                    ? null
                    : VelaIconButton(icon: VelaIcons.play, label: 'Lejátszás', size: 32, iconSize: 14, onPressed: widget.onPlay),
              ),
            ]),
          ),
        ),
      ),
    );
  }
}
