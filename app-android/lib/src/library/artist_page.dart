/// Előadóoldal: kerek kép, név, „3 album · 31 szám”, Lejátszás/Keverés, népszerű dalok,
/// albumok, közreműködések.
library;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../widgets.dart';
import 'album_grid.dart';

class ArtistPage extends ConsumerWidget {
  const ArtistPage({super.key, required this.id, required this.name});
  final int id;
  final String name;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final async = ref.watch(artistDetailProvider(id));
    final cover = async.value?.artist.cover;
    final glow = cover == null ? null : ref.watch(serverCoverColorProvider(cover)).value;
    return Scaffold(
      backgroundColor: Colors.transparent,
      body: PageGlow(
        color: glow,
        child: SafeArea(
          bottom: false,
          child: switch (async) {
            AsyncData(:final value) => _Body(detail: value),
            AsyncError(:final error) => Column(children: [
                const BackRow(),
                Expanded(child: LoadError(error: error, onRetry: () => ref.invalidate(artistDetailProvider(id)))),
              ]),
            _ => const Column(children: [BackRow(), Expanded(child: Loading())]),
          },
        ),
      ),
    );
  }
}

class _Body extends ConsumerWidget {
  const _Body({required this.detail});
  final ArtistDetail detail;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final a = detail.artist;
    final tracks = ref.watch(artistTracksProvider(a.id)).value ?? const <Track>[];
    final from = PlayingFrom(a.name, 'előadó');
    final player = ref.read(playerProvider.notifier);
    return CustomScrollView(slivers: [
      const SliverToBoxAdapter(child: BackRow()),
      SliverToBoxAdapter(
        child: Column(children: [
          Cover(a.cover, size: 170, round: true, glow: true),
          const SizedBox(height: 20),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: pageMargin),
            child: Text(a.name, textAlign: TextAlign.center, style: VelaTypography.h2.copyWith(fontSize: 28, color: c.textPrimary)),
          ),
          const SizedBox(height: 6),
          Text('${a.albumCount} album · ${a.trackCount} szám', style: VelaTypography.bodyLg.copyWith(color: c.textSecondary)),
          PlayShuffleButtons(
            onPlay: tracks.isEmpty ? null : () => player.playTracks(tracks, from: from),
            onShuffle: tracks.isEmpty ? null : () => player.playTracks(tracks, from: from, shuffle: true),
          ),
        ]),
      ),
      // Külön sávban az albumok, a koncertalbumok, az EP-k és kislemezek.
      for (final g in ReleaseGroup.values)
        if (detail.albums.where((a) => a.releaseType.group == g).toList() case final list when list.isNotEmpty) ...[
          SliverToBoxAdapter(child: SectionTitle(g.title)),
          SliverToBoxAdapter(child: AlbumStrip(albums: list, size: 140)),
        ],
      if (tracks.isNotEmpty) ...[
        const SliverToBoxAdapter(child: SectionTitle('Dalok')),
        SliverList.builder(
          itemCount: tracks.length.clamp(0, 10),
          itemBuilder: (_, i) => TrackTile(track: tracks[i], from: from, onPlay: () => player.playTracks(tracks, start: i, from: from)),
        ),
      ],
      if (detail.appearsOn.isNotEmpty) ...[
        const SliverToBoxAdapter(child: SectionTitle('Közreműködött')),
        SliverToBoxAdapter(child: AlbumStrip(albums: detail.appearsOn, size: 140)),
      ],
      const SliverToBoxAdapter(child: BottomGap()),
    ]);
  }
}
