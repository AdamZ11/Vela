/// Keresés: mező, legutóbbi keresések, böngészés minőség szerint; találatoknál a legjobb
/// találat, dalok, albumok, előadók.
library;

import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../library/album_grid.dart';
import '../library/artist_page.dart';
import '../shell/nav.dart';
import '../widgets.dart';

const _recentKey = 'search.recent';

class SearchPage extends ConsumerStatefulWidget {
  const SearchPage({super.key});

  @override
  ConsumerState<SearchPage> createState() => _SearchPageState();
}

class _SearchPageState extends ConsumerState<SearchPage> {
  final _field = TextEditingController();
  final _focus = FocusNode();
  Timer? _debounce;
  String _q = '';

  @override
  void dispose() {
    _debounce?.cancel();
    _field.dispose();
    _focus.dispose();
    super.dispose();
  }

  void _changed(String v) {
    _debounce?.cancel();
    _debounce = Timer(const Duration(milliseconds: 280), () => setState(() => _q = v.trim()));
  }

  /// Egy keresés a legutóbbiak közé (egy találat megnyitásakor).
  void _remember() {
    final q = _q;
    if (q.length < 2) return;
    final prefs = ref.read(preferencesProvider);
    final list = [q, ...(prefs.getStringList(_recentKey) ?? const <String>[]).where((x) => x.toLowerCase() != q.toLowerCase())].take(8).toList();
    prefs.setStringList(_recentKey, list);
  }

  void _use(String q) {
    _field.text = q;
    _field.selection = TextSelection.collapsed(offset: q.length);
    setState(() => _q = q);
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Scaffold(
      backgroundColor: Colors.transparent,
      body: PageGlow(
        color: const Color(0xFF6A4FB0),
        child: SafeArea(
          bottom: false,
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(pageMargin, 14, pageMargin, 14),
              child: Text('Keresés', style: VelaTypography.h1.copyWith(fontSize: 30, color: c.textPrimary)),
            ),
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: pageMargin),
              child: Container(
                height: 50,
                decoration: BoxDecoration(color: const Color(0x1FFFFFFF), borderRadius: BorderRadius.circular(14), border: Border.all(color: const Color(0x1AFFFFFF))),
                child: Row(children: [
                  const SizedBox(width: 14),
                  VelaSvgIcon(VelaIcons.search, size: 20, color: c.textSecondary),
                  const SizedBox(width: 10),
                  Expanded(
                    child: TextField(
                      controller: _field,
                      focusNode: _focus,
                      onChanged: _changed,
                      onSubmitted: (v) {
                        setState(() => _q = v.trim());
                        _remember();
                      },
                      textInputAction: TextInputAction.search,
                      style: VelaTypography.bodyLg.copyWith(color: c.textPrimary),
                      cursorColor: c.actionAccent,
                      decoration: InputDecoration(
                        isCollapsed: true,
                        border: InputBorder.none,
                        hintText: 'Előadó, album, dal, mappa',
                        hintStyle: VelaTypography.bodyLg.copyWith(color: c.textMuted),
                      ),
                    ),
                  ),
                  if (_field.text.isNotEmpty)
                    IconButton(
                      tooltip: 'Törlés',
                      onPressed: () {
                        _field.clear();
                        setState(() => _q = '');
                      },
                      icon: VelaSvgIcon(VelaIcons.close, size: 18, color: c.textSecondary),
                    ),
                ]),
              ),
            ),
            Expanded(child: _q.isEmpty ? _start(context) : _Results(q: _q, onOpen: _remember)),
          ]),
        ),
      ),
    );
  }

  Widget _start(BuildContext context) {
    final c = context.vela;
    final recent = ref.watch(preferencesProvider).getStringList(_recentKey) ?? const <String>[];
    return ListView(padding: EdgeInsets.only(bottom: bottomGap(context)), children: [
      if (recent.isNotEmpty) ...[
        const SmallCaps('Legutóbbi keresések', padding: EdgeInsets.fromLTRB(pageMargin, 24, pageMargin, 6)),
        for (final q in recent)
          InkWell(
            onTap: () => _use(q),
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: pageMargin, vertical: 12),
              child: Row(children: [
                VelaSvgIcon(VelaIcons.clock, size: 18, color: c.textMuted),
                const SizedBox(width: 14),
                Expanded(child: Text(q, style: VelaTypography.bodyLg.copyWith(color: c.textPrimary))),
              ]),
            ),
          ),
      ],
      const SmallCaps('Böngészés minőség szerint', padding: EdgeInsets.fromLTRB(pageMargin, 24, pageMargin, 10)),
      Padding(
        padding: const EdgeInsets.symmetric(horizontal: pageMargin),
        child: GridView.count(
          crossAxisCount: 2,
          shrinkWrap: true,
          physics: const NeverScrollableScrollPhysics(),
          mainAxisSpacing: 12,
          crossAxisSpacing: 12,
          childAspectRatio: 2.3,
          children: [
            for (final (q, color) in const [
              (Quality.hires, Color(0xFFB8742E)),
              (Quality.dsd, Color(0xFF6A4FB0)),
              (Quality.cd, Color(0xFF2F6F8F)),
              (Quality.lossy, Color(0xFF5A5A66)),
              (Quality.mqa, Color(0xFF1F7A70)),
            ])
              _QualityTile(quality: q, color: color),
          ],
        ),
      ),
    ]);
  }
}

class _QualityTile extends ConsumerWidget {
  const _QualityTile({required this.quality, required this.color});
  final Quality quality;
  final Color color;

  @override
  Widget build(BuildContext context, WidgetRef ref) => Material(
        borderRadius: BorderRadius.circular(14),
        clipBehavior: Clip.antiAlias,
        color: color.withValues(alpha: 0.55),
        child: InkWell(
          onTap: () => openPage(ref, QualityAlbumsPage(quality: quality)),
          child: Padding(
            padding: const EdgeInsets.all(14),
            child: Align(
              alignment: Alignment.bottomLeft,
              child: Text(quality.label, style: VelaTypography.titleSm.copyWith(color: Colors.white, fontWeight: FontWeight.w700)),
            ),
          ),
        ),
      );
}

class _Results extends ConsumerWidget {
  const _Results({required this.q, required this.onOpen});
  final String q;
  final VoidCallback onOpen;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final async = ref.watch(searchProvider(q));
    return switch (async) {
      AsyncData(:final value) when value.isEmpty => Padding(
          padding: const EdgeInsets.all(40),
          child: Text('Nincs találat erre: „$q”.', textAlign: TextAlign.center, style: VelaTypography.body.copyWith(color: c.textSecondary)),
        ),
      AsyncData(:final value) => _list(context, ref, value),
      AsyncError(:final error) => LoadError(error: error, onRetry: () => ref.invalidate(searchProvider(q))),
      _ => const Loading(),
    };
  }

  Widget _list(BuildContext context, WidgetRef ref, SearchResult r) {
    final c = context.vela;
    final from = PlayingFrom('„$q”', 'keresés');
    final player = ref.read(playerProvider.notifier);
    final best = r.artists.firstOrNull;
    final bestAlbum = best == null ? r.albums.firstOrNull : null;
    return NotificationListener<ScrollStartNotification>(
      onNotification: (_) {
        FocusScope.of(context).unfocus();
        return false;
      },
      child: ListView(padding: EdgeInsets.only(bottom: bottomGap(context)), children: [
        if (best != null || bestAlbum != null) ...[
          const SmallCaps('Legjobb találat', padding: EdgeInsets.fromLTRB(pageMargin, 22, pageMargin, 10)),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: pageMargin),
            child: GlassPanel(
              radius: 18,
              padding: EdgeInsets.zero,
              child: InkWell(
                borderRadius: BorderRadius.circular(18),
                onTap: () {
                  onOpen();
                  if (best != null) openPage(ref, ArtistPage(id: best.id, name: best.name));
                },
                child: best != null
                    ? Padding(
                        padding: const EdgeInsets.all(14),
                        child: Row(children: [
                          Cover(best.cover, size: 72, round: true),
                          const SizedBox(width: 16),
                          Expanded(
                            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                              Text(best.name, style: VelaTypography.title.copyWith(fontSize: 20, color: c.textPrimary)),
                              const SizedBox(height: 2),
                              Text('Előadó · ${best.albumCount} album', style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
                            ]),
                          ),
                        ]),
                      )
                    : AlbumRow(album: bestAlbum!),
              ),
            ),
          ),
        ],
        if (r.tracks.isNotEmpty) ...[
          const SmallCaps('Dalok', padding: EdgeInsets.fromLTRB(pageMargin, 22, pageMargin, 4)),
          for (var i = 0; i < r.tracks.length; i++)
            TrackTile(
              track: r.tracks[i],
              from: from,
              onPlay: () {
                onOpen();
                player.playTracks(r.tracks, start: i, from: from);
              },
            ),
        ],
        if (r.albums.length > (bestAlbum == null ? 0 : 1)) ...[
          const SmallCaps('Albumok', padding: EdgeInsets.fromLTRB(pageMargin, 22, pageMargin, 4)),
          for (final a in r.albums.skip(bestAlbum == null ? 0 : 1)) AlbumRow(album: a),
        ],
        if (r.artists.length > 1) ...[
          const SmallCaps('Előadók', padding: EdgeInsets.fromLTRB(pageMargin, 22, pageMargin, 4)),
          for (final a in r.artists.skip(1))
            InkWell(
              onTap: () {
                onOpen();
                openPage(ref, ArtistPage(id: a.id, name: a.name));
              },
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: pageMargin, vertical: 8),
                child: Row(children: [
                  Cover(a.cover, size: 52, round: true),
                  const SizedBox(width: 14),
                  Expanded(child: Text(a.name, style: VelaTypography.bodyLg.copyWith(color: c.textPrimary))),
                ]),
              ),
            ),
        ],
      ]),
    );
  }
}

/// Albumok egy minőségi szinten (Hi-Res, DSD, CD-minőség, Veszteséges).
class QualityAlbumsPage extends ConsumerStatefulWidget {
  const QualityAlbumsPage({super.key, required this.quality});
  final Quality quality;

  @override
  ConsumerState<QualityAlbumsPage> createState() => _QualityAlbumsPageState();
}

class _QualityAlbumsPageState extends ConsumerState<QualityAlbumsPage> {
  late final PagedList<AlbumSummary> _list = PagedList<AlbumSummary>(
    (offset, limit) => ref.read(apiProvider).albums(quality: widget.quality, sort: 'added', limit: limit, offset: offset),
    pageSize: 60,
  )
    ..addListener(() {
      if (mounted) setState(() {});
    })
    ..more();

  @override
  void dispose() {
    _list.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Scaffold(
      backgroundColor: Colors.transparent,
      body: PageGlow(
        child: SafeArea(
          bottom: false,
          child: NotificationListener<ScrollNotification>(
            onNotification: (n) {
              if (n.metrics.pixels > n.metrics.maxScrollExtent - 900) _list.more();
              return false;
            },
            child: CustomScrollView(slivers: [
              const SliverToBoxAdapter(child: BackRow()),
              SliverToBoxAdapter(
                child: Padding(
                  padding: const EdgeInsets.fromLTRB(pageMargin, 0, pageMargin, 16),
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Text(widget.quality.label, style: VelaTypography.h1.copyWith(fontSize: 30, color: c.textPrimary)),
                    if (_list.total != null) Text('${_list.total} album', style: VelaTypography.body.copyWith(color: c.textSecondary)),
                  ]),
                ),
              ),
              if (_list.isEmpty)
                SliverToBoxAdapter(
                  child: Padding(
                    padding: const EdgeInsets.all(40),
                    child: Text('Ebben a minőségben nincs album.', textAlign: TextAlign.center, style: TextStyle(color: c.textSecondary)),
                  ),
                ),
              AlbumGridSliver(albums: _list.items),
              SliverToBoxAdapter(
                child: _list.error != null
                    ? LoadError(error: _list.error!, onRetry: _list.more)
                    : (_list.loading ? const Loading() : const BottomGap()),
              ),
            ]),
          ),
        ),
      ),
    );
  }
}
