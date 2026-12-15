/// Előadóoldal (E1 · Borítófény): kerek kép a borító fényével, név, összesítő, Lejátszás /
/// Keverés / Rádió; a Top 5 (az előadó legnépszerűbb számai), a videóklippek, a hasonló előadók
/// (K1), a diszkográfia típusonként vízszintes sávokban (D3); végül az összes szám rendezhetően
/// (S2), lenyitva.
library;

import 'dart:ui' show ImageFilter;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../shell/nav.dart';
import '../videos/videos_page.dart' show VideoStrip;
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

/// A rendezés oszlopai a telefonon (a fejléc helyett egy választóban).
const _sortLabels = {
  TrackColumn.title: 'Cím',
  TrackColumn.album: 'Album',
  TrackColumn.bpm: 'Tempó (BPM)',
  TrackColumn.key: 'Hangnem',
  TrackColumn.loudness: 'Hangosság',
  TrackColumn.format: 'Formátum',
  TrackColumn.duration: 'Hossz',
};

class _Body extends ConsumerStatefulWidget {
  const _Body({required this.detail});
  final ArtistDetail detail;

  @override
  ConsumerState<_Body> createState() => _BodyState();
}

class _BodyState extends ConsumerState<_Body> {
  ColumnSort? _sort;
  bool _allSongs = false;

  /// Rendezés választása: ugyanazt újra választva növekvő → csökkenő → alapértelmezett.
  Future<void> _pickSort() async {
    final c = context.vela;
    final picked = await showVelaSheet<TrackColumn>(
      context,
      builder: (context) => Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(pageMargin, 4, pageMargin, 8),
          child: Text('Rendezés', style: VelaTypography.title.copyWith(color: c.textPrimary)),
        ),
        for (final e in _sortLabels.entries)
          InkWell(
            onTap: () => Navigator.of(context).pop(e.key),
            child: SizedBox(
              height: 50,
              child: Row(children: [
                const SizedBox(width: pageMargin),
                Expanded(
                  child: Text(e.value,
                      style: VelaTypography.bodyLg.copyWith(color: _sort?.column == e.key ? c.actionAccentText : c.textPrimary)),
                ),
                if (_sort?.column == e.key)
                  Text(_sort!.descending ? 'csökkenő ↓' : 'növekvő ↑', style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
                const SizedBox(width: pageMargin),
              ]),
            ),
          ),
        const SizedBox(height: 8),
      ]),
    );
    if (picked != null && mounted) setState(() => _sort = ColumnSort.next(_sort, picked));
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final detail = widget.detail;
    final a = detail.artist;
    final tracks = ref.watch(artistTracksProvider(a.id)).value ?? const <Track>[];
    final order = sortedOrder(tracks, _sort);
    final ordered = [for (final i in order) tracks[i]];
    final from = PlayingFrom(a.name, 'előadó');
    final player = ref.read(playerProvider.notifier);
    final similar = ref.watch(similarArtistsProvider(a.id)).value ?? const <ArtistSummary>[];
    // Top 5: a legnépszerűbb számai; ha még senki nem hallgatta, az első öt szám.
    final top = ref.watch(artistTopTracksProvider(a.id)).value ?? const <Track>[];
    final five = top.isNotEmpty ? top : tracks.take(5).toList();
    final videos = ref.watch(artistVideosProvider(a.id)).value ?? const <Video>[];
    final genre = detail.albums.map((al) => al.genre?.trim()).whereType<String>().where((g) => g.isNotEmpty).firstOrNull;

    String detailLine(Track t) => [
          t.albumTitle,
          if (t.bpm != null) '${t.bpm!.round()} BPM',
          ?t.camelot,
          if (t.loudness != null) '${formatDb(t.loudness!)} dB',
        ].join(' · ');

    return CustomScrollView(slivers: [
      SliverToBoxAdapter(
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          // Széles fejléc a borító színeiből (az ötletoldal szerint): elmosott kép, alul a háttérbe olvad.
          SizedBox(
            height: 250,
            child: Stack(fit: StackFit.expand, children: [
              if (ref.watch(coverImageProvider((a.cover, 512))) case final img?)
                ImageFiltered(
                  imageFilter: ImageFilter.blur(sigmaX: 30, sigmaY: 30, tileMode: TileMode.decal),
                  child: Opacity(opacity: 0.75, child: Image(image: img, fit: BoxFit.cover)),
                ),
              const DecoratedBox(
                decoration: BoxDecoration(
                  gradient: LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color(0x00000000), Color(0xFF0A0A0C)], stops: [0.35, 1]),
                ),
              ),
              const Positioned(left: 0, right: 0, top: 0, child: BackRow()),
              Positioned(
                left: pageMargin,
                right: pageMargin,
                bottom: 8,
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Text(['ELŐADÓ', if (videos.isNotEmpty) '${videos.length} VIDEÓ'].join(' · '),
                      style: VelaTypography.labelCaps.copyWith(fontSize: 10, letterSpacing: 1, color: const Color(0xFFD4D4D8))),
                  const SizedBox(height: 4),
                  Text(a.name, maxLines: 2, overflow: TextOverflow.ellipsis, style: VelaTypography.h2.copyWith(fontSize: 32, color: c.textPrimary)),
                  const SizedBox(height: 4),
                  Text(
                    ['${a.albumCount} album', '${tracks.isEmpty ? a.trackCount : tracks.length} szám', ?genre].join(' · '),
                    style: VelaTypography.body.copyWith(color: c.textSecondary),
                  ),
                ]),
              ),
            ]),
          ),
          Padding(
            padding: const EdgeInsets.fromLTRB(pageMargin, 16, pageMargin, 4),
            child: Row(children: [
              Expanded(flex: 4, child: PillButton(label: 'Lejátszás', icon: VelaIcons.play, onPressed: tracks.isEmpty ? null : () => player.playTracks(tracks, from: from))),
              const SizedBox(width: 10),
              Expanded(
                flex: 3,
                child: PillButton(
                  label: 'Keverés',
                  icon: VelaIcons.shuffle,
                  primary: false,
                  onPressed: tracks.isEmpty ? null : () => player.playTracks(tracks, from: from, shuffle: true),
                ),
              ),
              const SizedBox(width: 10),
              Expanded(flex: 3, child: PillButton(label: 'Rádió', primary: false, onPressed: () => player.startRadio(artistId: a.id, name: a.name))),
            ]),
          ),
        ]),
      ),
      if (five.isNotEmpty) ...[
        SliverToBoxAdapter(
          child: Padding(
            padding: const EdgeInsets.fromLTRB(pageMargin, 26, pageMargin, 6),
            child: Row(crossAxisAlignment: CrossAxisAlignment.baseline, textBaseline: TextBaseline.alphabetic, children: [
              Text(top.isNotEmpty ? 'Top 5' : 'Számok', style: VelaTypography.title.copyWith(fontSize: 20, color: c.textPrimary)),
              const Spacer(),
              if (top.isNotEmpty) Text('legnépszerűbb számai', style: VelaTypography.caption.copyWith(color: c.textMuted)),
            ]),
          ),
        ),
        SliverList.builder(
          itemCount: five.length,
          itemBuilder: (_, i) => TrackTile(
            track: five[i],
            from: from,
            subtitle: detailLine(five[i]),
            onPlay: () => player.playTracks(five, start: i, from: from),
          ),
        ),
      ],
      if (videos.isNotEmpty) ...[
        const SliverToBoxAdapter(child: SectionTitle('Videóklippek')),
        SliverToBoxAdapter(child: VideoStrip(videos: videos)),
      ],
      if (similar.isNotEmpty) ...[
        const SliverToBoxAdapter(child: SectionTitle('Hasonló előadók')),
        SliverToBoxAdapter(
          child: SizedBox(
            height: 140,
            child: ListView.separated(
              scrollDirection: Axis.horizontal,
              padding: const EdgeInsets.symmetric(horizontal: pageMargin),
              itemCount: similar.length,
              separatorBuilder: (_, _) => const SizedBox(width: 16),
              itemBuilder: (_, i) {
                final s = similar[i];
                return Semantics(
                  button: true,
                  label: s.name,
                  child: GestureDetector(
                    behavior: HitTestBehavior.opaque,
                    onTap: () => openPage(ref, ArtistPage(id: s.id, name: s.name)),
                    child: SizedBox(
                      width: 96,
                      child: Column(children: [
                        Cover(s.cover, size: 96, round: true),
                        const SizedBox(height: 8),
                        Text(s.name,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            textAlign: TextAlign.center,
                            style: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w500, color: c.textPrimary)),
                      ]),
                    ),
                  ),
                );
              },
            ),
          ),
        ),
      ],
      // Típusonként egy-egy vízszintes sáv, a legújabb elöl.
      for (final g in ReleaseGroup.values)
        if ([...detail.albums.where((al) => al.releaseType.group == g)]..sort((x, y) => (y.year ?? 0).compareTo(x.year ?? 0)) case final list
            when list.isNotEmpty) ...[
          SliverToBoxAdapter(child: SectionTitle(g.title)),
          SliverToBoxAdapter(child: AlbumStrip(albums: list, size: 140)),
        ],
      if (detail.appearsOn.isNotEmpty) ...[
        const SliverToBoxAdapter(child: SectionTitle('Közreműködött')),
        SliverToBoxAdapter(child: AlbumStrip(albums: detail.appearsOn, size: 140)),
      ],
      if (tracks.isNotEmpty && _allSongs) ...[
        SliverToBoxAdapter(
          child: Padding(
            padding: const EdgeInsets.fromLTRB(pageMargin, 26, pageMargin - 6, 6),
            child: Row(crossAxisAlignment: CrossAxisAlignment.center, children: [
              Expanded(child: Text('Összes szám', maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.title.copyWith(fontSize: 20, color: c.textPrimary))),
              TextButton(
                onPressed: _pickSort,
                style: TextButton.styleFrom(foregroundColor: c.textSecondary),
                child: Text(
                  _sort == null ? 'Rendezés' : '${_sortLabels[_sort!.column]} ${_sort!.descending ? '↓' : '↑'}',
                  style: VelaTypography.bodySm.copyWith(color: _sort == null ? c.textSecondary : c.actionAccentText),
                ),
              ),
            ]),
          ),
        ),
        SliverList.builder(
          itemCount: ordered.length,
          itemBuilder: (_, i) => TrackTile(
            track: ordered[i],
            from: from,
            subtitle: detailLine(ordered[i]),
            onPlay: () => player.playTracks(ordered, start: i, from: from),
          ),
        ),
      ],
      if (!_allSongs && tracks.length > five.length)
        SliverToBoxAdapter(
          child: Padding(
            padding: const EdgeInsets.fromLTRB(pageMargin, 24, pageMargin, 0),
            child: PillButton(label: 'Összes szám (${tracks.length})', primary: false, onPressed: () => setState(() => _allSongs = true)),
          ),
        ),
      const SliverToBoxAdapter(child: BottomGap()),
    ]);
  }
}
