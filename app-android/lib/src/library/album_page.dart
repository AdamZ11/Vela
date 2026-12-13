/// Albumoldal: nagy borító a saját színével fénylő háttér előtt, cím, előadó, év, minőség,
/// Lejátszás és Keverés, a számok sorszámmal (több lemeznél lemezenként).
library;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../actions/track_sheet.dart';
import '../shell/nav.dart';
import '../widgets.dart';
import 'artist_page.dart';

class AlbumPage extends ConsumerStatefulWidget {
  const AlbumPage({super.key, required this.id, this.versionId});
  final int id;
  final int? versionId;

  @override
  ConsumerState<AlbumPage> createState() => _AlbumPageState();
}

class _AlbumPageState extends ConsumerState<AlbumPage> {
  late int? _version = widget.versionId;

  @override
  Widget build(BuildContext context) {
    final async = ref.watch(albumDetailProvider((widget.id, _version)));
    final cover = async.value?.version?.cover ?? async.value?.album.cover;
    final glow = cover == null ? null : ref.watch(serverCoverColorProvider(cover)).value;
    return Scaffold(
      backgroundColor: Colors.transparent,
      body: PageGlow(
        color: glow,
        child: SafeArea(
          bottom: false,
          child: switch (async) {
            AsyncData(:final value) => _body(context, value),
            AsyncError(:final error) => Column(children: [
                const BackRow(),
                Expanded(child: LoadError(error: error, onRetry: () => ref.invalidate(albumDetailProvider((widget.id, _version))))),
              ]),
            _ => const Column(children: [BackRow(), Expanded(child: Loading())]),
          },
        ),
      ),
    );
  }

  Widget _body(BuildContext context, AlbumDetail d) {
    final c = context.vela;
    final a = d.album;
    final v = d.version;
    final from = PlayingFrom(a.title, 'album', albumId: a.id);
    final fav = ref.watch(favoritesProvider).value?.albums.contains(a.id) ?? false;
    final discs = {for (final t in d.tracks) t.discNo ?? 1};
    final player = ref.read(playerProvider.notifier);
    final duration = v?.durationMs ?? a.durationMs;
    return CustomScrollView(slivers: [
      SliverToBoxAdapter(
        child: BackRow(actions: [
          IconButton(
            tooltip: fav ? 'Eltávolítás a kedvencek közül' : 'Kedvencekhez',
            icon: HeartIcon(filled: fav, size: 22),
            onPressed: () {
              final container = ProviderScope.containerOf(context, listen: false);
              container.read(favoritesProvider.notifier).toggleAlbum(a.id).catchError((Object e) => showErrorIn(container, 'A kedvenc nem változott', e));
            },
          ),
          TopIcon(VelaIcons.more, tooltip: 'Műveletek', onPressed: () => showTrackSheet(context, ref, TrackTarget.album(a, ref))),
        ]),
      ),
      SliverToBoxAdapter(
        child: Column(children: [
          const SizedBox(height: 6),
          Cover(v?.cover ?? a.cover, size: 210, radius: 16, glow: true),
          const SizedBox(height: 22),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: pageMargin),
            child: Text(a.title, textAlign: TextAlign.center, style: VelaTypography.h2.copyWith(fontSize: 26, color: c.textPrimary)),
          ),
          const SizedBox(height: 6),
          GestureDetector(
            onTap: () => openPage(ref, ArtistPage(id: a.artist.id, name: a.artist.name)),
            child: Text([a.artist.name, if ((v?.year ?? a.year) != null) '${v?.year ?? a.year}'].join(' · '),
                style: VelaTypography.bodyLg.copyWith(color: c.textSecondary)),
          ),
          const SizedBox(height: 12),
          Wrap(spacing: 8, runSpacing: 6, alignment: WrapAlignment.center, crossAxisAlignment: WrapCrossAlignment.center, children: [
            QualityTag(v ?? a, full: true),
            if (v?.explicit ?? a.explicit) const ExplicitMark(),
            Text('${a.releaseType.label} · ${d.tracks.length} szám · ${longDuration(duration)}', style: VelaTypography.bodySm.copyWith(color: c.textMuted)),
          ]),
          if (d.versions.length > 1)
            Padding(
              padding: const EdgeInsets.only(top: 14),
              child: SingleChildScrollView(
                scrollDirection: Axis.horizontal,
                padding: const EdgeInsets.symmetric(horizontal: pageMargin),
                child: FilterChips<int>(
                  options: [for (final x in d.versions) (x.id, [x.resolution, if (x.label != null) x.label!].join(' · '))],
                  selected: d.versionId,
                  onSelected: (id) => setState(() => _version = id),
                ),
              ),
            ),
          PlayShuffleButtons(
            onPlay: d.tracks.isEmpty ? null : () => player.playTracks(d.tracks, from: from),
            onShuffle: d.tracks.isEmpty ? null : () => player.playTracks(d.tracks, from: from, shuffle: true),
          ),
          const SizedBox(height: 10),
        ]),
      ),
      SliverList.builder(
        itemCount: d.tracks.length,
        itemBuilder: (context, i) {
          final t = d.tracks[i];
          final header = discs.length > 1 && (i == 0 || (d.tracks[i - 1].discNo ?? 1) != (t.discNo ?? 1));
          final tile = TrackTile(
            track: t,
            number: t.trackNo ?? i + 1,
            subtitle: [if (t.artist != null && t.artist != a.artist.name) t.shownArtist, formatDurationMs(t.durationMs)].join(' · '),
            showBadge: t.format != (v?.format ?? a.format),
            from: from,
            onPlay: () => player.playTracks(d.tracks, start: i, from: from),
          );
          return header ? Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [SmallCaps('${t.discNo ?? 1}. lemez'), tile]) : tile;
        },
      ),
      const SliverToBoxAdapter(child: BottomGap()),
    ]);
  }
}
