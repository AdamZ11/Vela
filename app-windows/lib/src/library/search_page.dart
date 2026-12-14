import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../shell/nav.dart';
import '../shell/top_bar.dart' show Highlighted, searchFocusProvider;
import 'home_page.dart' show playAlbum;
import 'widgets.dart';

enum _Tab { all, tracks, albums, artists }

/// A teljes találati oldal: fülek (Mind, Dalok, Albumok, Előadók) számlálóval.
class SearchPage extends ConsumerStatefulWidget {
  const SearchPage({super.key, required this.query});
  final String query;

  @override
  ConsumerState<SearchPage> createState() => _SearchPageState();
}

class _SearchPageState extends ConsumerState<SearchPage> {
  _Tab _tab = _Tab.all;

  /// Gépelés közben az előző találatok maradnak, amíg az új betölt (nem villan körbe forgóra).
  SearchResult? _last;

  @override
  void initState() {
    super.initState();
    if (widget.query.isEmpty) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) ref.read(searchFocusProvider).requestFocus();
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final q = widget.query;
    if (q.isEmpty) {
      return EmptyNote(title: 'Keresés', text: 'Írd be fent egy előadó, album vagy dal nevét. Az ékezet és a kis- és nagybetű nem számít.');
    }
    final fresh = ref.watch(searchProvider(q));
    if (fresh.value case final v?) _last = v;
    final AsyncValue<SearchResult> result = fresh.isLoading && fresh.value == null && _last != null ? AsyncData(_last!) : fresh;
    return switch (result) {
      AsyncError(:final error) => LoadError(error: error, onRetry: () => ref.invalidate(searchProvider(q))),
      AsyncValue(:final value?) when value.isEmpty =>
        EmptyNote(title: 'Nincs találat', text: 'Erre nincs találat: „$q”. Próbáld rövidebben, vagy más írásmóddal.'),
      AsyncValue(:final value?) => ListView(
          padding: const EdgeInsets.only(bottom: VelaSpace.s8),
          children: [
            CountTabs<_Tab>(
              options: [
                (_Tab.all, 'Mind', value.count),
                (_Tab.tracks, 'Dalok', value.tracks.length),
                (_Tab.albums, 'Albumok', value.albums.length),
                (_Tab.artists, 'Előadók', value.artists.length),
              ],
              selected: _tab,
              onSelected: (t) => setState(() => _tab = t),
            ),
            const SizedBox(height: VelaSpace.s6),
            ..._body(value, c),
          ],
        ),
      _ => Center(child: SizedBox.square(dimension: 24, child: CircularProgressIndicator(strokeWidth: 2, color: c.textSecondary))),
    };
  }

  List<Widget> _body(SearchResult r, VelaColorScheme c) {
    final nav = ref.read(navProvider.notifier);
    final q = widget.query;
    Widget tracks(List<Track> list) => GlassPanel(
          padding: const EdgeInsets.all(VelaSpace.s2),
          child: SortableTracks(
            tracks: list,
            onPlay: (ordered, start) => ref.read(playerProvider.notifier).playTracks(ordered, start: start, from: PlayingFrom(q, 'keresés')),
          ),
        );
    Widget albums(List<AlbumSummary> list) => LayoutBuilder(
          builder: (context, box) => Wrap(spacing: VelaSpace.s5, runSpacing: VelaSpace.s6, children: [
            for (final a in list)
              SizedBox(width: 180, child: AlbumCard(album: a, onOpen: () => nav.go(AlbumDest(a.id)), onPlay: () => playAlbum(ref, a.id))),
          ]),
        );
    Widget artists(List<ArtistSummary> list) => Wrap(spacing: VelaSpace.s5, runSpacing: VelaSpace.s6, children: [
          for (final a in list) _ArtistTile(artist: a, query: q, onTap: () => nav.go(AlbumsDest(artistId: a.id, artistName: a.name))),
        ]);

    switch (_tab) {
      case _Tab.tracks:
        return [if (r.tracks.isEmpty) const _None() else tracks(r.tracks)];
      case _Tab.albums:
        return [if (r.albums.isEmpty) const _None() else albums(r.albums)];
      case _Tab.artists:
        return [if (r.artists.isEmpty) const _None() else artists(r.artists)];
      case _Tab.all:
        final best = r.artists.isNotEmpty ? r.artists.first : null;
        final bestAlbum = best == null && r.albums.isNotEmpty ? r.albums.first : null;
        return [
          LayoutBuilder(builder: (context, box) {
            final top = <Widget>[
              if (best != null || bestAlbum != null)
                SizedBox(
                  width: box.maxWidth >= 1000 ? 340 : double.infinity,
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    const SectionHeader('Legjobb találat'),
                    SizedBox(width: double.infinity, child: _BestHit(artist: best, album: bestAlbum, query: q)),
                  ]),
                ),
              if (r.tracks.isNotEmpty)
                Expanded(
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    const SectionHeader('Dalok'),
                    tracks(r.tracks.take(5).toList()),
                  ]),
                ),
            ];
            if (box.maxWidth >= 1000) {
              return Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                for (final (i, w) in top.indexed) ...[if (i > 0) const SizedBox(width: VelaSpace.s6), w],
              ]);
            }
            return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              for (final w in top) w is Expanded ? w.child : w,
            ]);
          }),
          if (r.albums.isNotEmpty) ...[const SizedBox(height: VelaSpace.s8), const SectionHeader('Albumok'), albums(r.albums.take(10).toList())],
          if (r.artists.length > 1) ...[const SizedBox(height: VelaSpace.s8), const SectionHeader('Előadók'), artists(r.artists)],
        ];
    }
  }
}

class _None extends StatelessWidget {
  const _None();

  @override
  Widget build(BuildContext context) => Text('Ebben a csoportban nincs találat.', style: VelaTypography.body.copyWith(color: context.vela.textSecondary));
}

class _BestHit extends ConsumerWidget {
  const _BestHit({this.artist, this.album, required this.query});
  final ArtistSummary? artist;
  final AlbumSummary? album;
  final String query;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final nav = ref.read(navProvider.notifier);
    final a = artist;
    final cover = a != null ? a.cover : album!.cover;
    final name = a != null ? a.name : album!.title;
    final sub = a != null ? 'Előadó · ${a.albumCount} album · ${a.trackCount} szám' : '${album!.releaseType.label} · ${album!.artist.name}';
    return GestureDetector(
      onTap: () => a != null ? nav.go(AlbumsDest(artistId: a.id, artistName: a.name)) : nav.go(AlbumDest(album!.id)),
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        child: GlassPanel(
          padding: const EdgeInsets.all(VelaSpace.s5),
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            CoverBox(image: ref.watch(coverImageProvider((cover, 256))), size: 120, radius: a != null ? 60 : VelaRadius.card, shadow: true),
            const SizedBox(height: VelaSpace.s5),
            Highlighted(name, query, style: VelaTypography.h1.copyWith(color: c.textPrimary), maxLines: 2),
            const SizedBox(height: VelaSpace.s1),
            Text(sub, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
          ]),
        ),
      ),
    );
  }
}

class _ArtistTile extends ConsumerWidget {
  const _ArtistTile({required this.artist, required this.query, required this.onTap});
  final ArtistSummary artist;
  final String query;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    return GestureDetector(
      onTap: onTap,
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        child: SizedBox(
          width: 150,
          child: Column(children: [
            CoverBox(image: ref.watch(coverImageProvider((artist.cover, 256))), size: 140, radius: 70, shadow: true),
            const SizedBox(height: VelaSpace.s3),
            Highlighted(artist.name, query, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
            Text('${artist.albumCount} album', style: VelaTypography.meta.copyWith(color: c.textSecondary)),
          ]),
        ),
      ),
    );
  }
}
