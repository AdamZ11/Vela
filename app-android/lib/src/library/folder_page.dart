/// Mappák: a szerver zenemappái fájlrendszer-szerűen (morzsasor, almappák, számok).
library;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

import '../actions/track_sheet.dart';
import '../shell/nav.dart';
import '../widgets.dart';

/// Egy mappa önálló oldalként (a Zenetár „Mappák” füléről nyílik).
class FolderPage extends StatelessWidget {
  const FolderPage({super.key, required this.path, required this.name});
  final String path;
  final String name;

  @override
  Widget build(BuildContext context) => Scaffold(
    backgroundColor: Colors.transparent,
    body: PageGlow(
      child: SafeArea(
        bottom: false,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            const BackRow(),
            Padding(
              padding: const EdgeInsets.fromLTRB(pageMargin, 0, pageMargin, 6),
              child: Text(
                name,
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
                style: VelaTypography.h2.copyWith(fontSize: 24, color: context.vela.textPrimary),
              ),
            ),
            Expanded(child: FolderList(path: path)),
          ],
        ),
      ),
    ),
  );
}

/// Egy mappa tartalma görgethető listában (`null`: a gyökerek).
class FolderList extends ConsumerWidget {
  const FolderList({super.key, required this.path});
  final String? path;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final async = ref.watch(browseProvider(path));
    return switch (async) {
      AsyncData(:final value) => _content(context, ref, value),
      AsyncError(:final error) => LoadError(error: error, onRetry: () => ref.invalidate(browseProvider(path))),
      _ => const Loading(),
    };
  }

  Widget _content(BuildContext context, WidgetRef ref, BrowseResult b) {
    final c = context.vela;
    final name = b.breadcrumbs.lastOrNull?.name ?? 'Mappák';
    final from = PlayingFrom(name, 'mappa');
    final player = ref.read(playerProvider.notifier);
    if (b.folders.isEmpty && b.tracks.isEmpty) {
      return Center(
        child: Text('Ez a mappa üres.', style: VelaTypography.body.copyWith(color: c.textSecondary)),
      );
    }
    return ListView(
      padding: EdgeInsets.only(bottom: bottomGap(context)),
      children: [
        if (b.tracks.isNotEmpty)
          Padding(
            padding: const EdgeInsets.fromLTRB(pageMargin, 8, pageMargin, 8),
            child: Row(
              children: [
                Expanded(
                  child: PillButton(
                    label: 'Lejátszás',
                    icon: VelaIcons.play,
                    onPressed: () => player.playTracks(b.tracks, from: from),
                  ),
                ),
                const SizedBox(width: 12),
                Expanded(
                  child: PillButton(
                    label: 'Keverés',
                    icon: VelaIcons.shuffle,
                    primary: false,
                    onPressed: () => player.playTracks(b.tracks, from: from, shuffle: true),
                  ),
                ),
              ],
            ),
          ),
        for (final f in b.folders)
          InkWell(
            onTap: () => openPage(ref, FolderPage(path: f.path, name: f.name)),
            onLongPress: () => showTrackSheet(
              context,
              ref,
              TrackTarget.withClient(
                ref,
                (api) => TrackTarget(
                  title: f.name,
                  subtitle: '${f.trackCount} szám',
                  cover: f.cover,
                  load: () => api.folderTracks(f.path),
                  from: PlayingFrom(f.name, 'mappa'),
                ),
              ),
            ),
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: pageMargin, vertical: 8),
              child: Row(
                children: [
                  if (f.cover != null)
                    Cover(f.cover, size: 48, radius: 8)
                  else
                    Container(
                      width: 48,
                      height: 48,
                      decoration: BoxDecoration(color: const Color(0x14FFFFFF), borderRadius: BorderRadius.circular(8)),
                      alignment: Alignment.center,
                      child: VelaSvgIcon(VelaIcons.folder, size: 22, color: c.textSecondary),
                    ),
                  const SizedBox(width: 14),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          f.name,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: VelaTypography.bodyLg.copyWith(fontWeight: FontWeight.w500, color: c.textPrimary),
                        ),
                        Text(
                          [if (f.trackCount > 0) '${f.trackCount} szám', if (f.totalBytes > 0) formatBytes(f.totalBytes)].join(' · '),
                          style: VelaTypography.bodySm.copyWith(color: c.textSecondary),
                        ),
                      ],
                    ),
                  ),
                  if (f.format != null && f.quality != null) FormatTag(f.format!, tone: toneOfServer(f.quality!)),
                  const SizedBox(width: 4),
                  VelaSvgIcon(VelaIcons.chevronRight, size: 18, color: c.textMuted),
                ],
              ),
            ),
          ),
        for (var i = 0; i < b.tracks.length; i++)
          TrackTile(
            track: b.tracks[i],
            from: from,
            subtitle: [b.tracks[i].shownArtist, formatDurationMs(b.tracks[i].durationMs)].join(' · '),
            onPlay: () => player.playTracks(b.tracks, start: i, from: from),
          ),
      ],
    );
  }
}
