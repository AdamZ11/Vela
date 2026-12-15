import 'dart:math' as math;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../shell/nav.dart';
import 'discover_page.dart' show startRadio;
import 'home_page.dart' show playAlbum;
import 'track_menu.dart';
import 'videos_page.dart' show VideoCard;
import 'widgets.dart';

enum ArtistSort {
  name('Név szerint'),
  albums('Albumok száma'),
  added('Nemrég hozzáadva');

  const ArtistSort(this.label);
  final String label;
}

/// Az előadó összes számának lejátszása (keverve is).
Future<void> playArtist(WidgetRef ref, int id, String name, {bool shuffle = false}) async {
  try {
    final tracks = await ref.read(artistTracksProvider(id).future);
    ref.read(playerProvider.notifier).playTracks(tracks, from: PlayingFrom(name, 'előadó'), shuffle: shuffle);
  } catch (e) {
    ref.read(toastProvider.notifier).show('Az előadó számai nem játszhatók', detail: e is ApiException ? e.message : '$e', tone: ToastTone.error);
  }
}

/// Előadók: kerek képek rácsban, jobbra a kezdőbetűk (név szerinti rendezésnél ugrik).
class ArtistsPage extends ConsumerStatefulWidget {
  const ArtistsPage({super.key});

  @override
  ConsumerState<ArtistsPage> createState() => _ArtistsPageState();
}

class _ArtistsPageState extends ConsumerState<ArtistsPage> {
  static const _gap = VelaSpace.s5;
  static const _rowGap = 28.0;
  var _sort = ArtistSort.name;
  late PagedList<ArtistSummary> _list = _make();
  final _scroll = ScrollController();
  int _columns = 6;
  double _rowExtent = 220;
  String? _letter;

  PagedList<ArtistSummary> _make() {
    final api = ref.read(apiProvider);
    final sort = _sort.name;
    final list = PagedList<ArtistSummary>((offset, limit) async {
      try {
        return await api.artists(sort: sort, limit: limit, offset: offset);
      } catch (e) {
        ref.read(connectionProvider.notifier).reportFailure(e);
        rethrow;
      }
    });
    list.more();
    return list;
  }

  void _reload() {
    final old = _list;
    setState(() => _list = _make());
    old.dispose();
    if (_scroll.hasClients) _scroll.jumpTo(0);
  }

  @override
  void dispose() {
    _list.dispose();
    _scroll.dispose();
    super.dispose();
  }

  bool _onScroll(ScrollNotification n) {
    if (n.metrics.pixels > n.metrics.maxScrollExtent - 800) _list.more();
    if (_sort == ArtistSort.name) {
      final letters = ref.read(artistLettersProvider).value ?? const [];
      final first = (n.metrics.pixels / (_rowExtent + _rowGap)).floor() * _columns;
      String? cur;
      for (final l in letters) {
        if (l.offset <= first) cur = l.letter;
      }
      if (cur != _letter) setState(() => _letter = cur);
    }
    return false;
  }

  /// Az első ilyen betűs előadóhoz görget (előbb betölti a listát odáig).
  Future<void> _jump(ArtistLetter l) async {
    setState(() => _letter = l.letter);
    while (_list.items.length <= l.offset && !_list.done && _list.error == null) {
      await _list.more();
      if (!mounted) return;
    }
    await WidgetsBinding.instance.endOfFrame;
    if (!mounted || !_scroll.hasClients) return;
    final target = (l.offset ~/ _columns) * (_rowExtent + _rowGap);
    await _scroll.animateTo(math.min(target, _scroll.position.maxScrollExtent), duration: VelaMotion.slow, curve: VelaMotion.standard);
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    ref.listen(libraryEpochProvider, (_, _) => _reload());
    final letters = _sort == ArtistSort.name ? ref.watch(artistLettersProvider).value ?? const <ArtistLetter>[] : const <ArtistLetter>[];
    return ListenableBuilder(
      listenable: _list,
      builder: (context, _) {
        final items = _list.items;
        final total = _list.total;
        return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          PageTitle(
            'Előadók',
            count: total == null ? null : '$total előadó',
            trailing: SortMenu<ArtistSort>(
              values: ArtistSort.values,
              selected: _sort,
              label: (s) => s.label,
              onSelected: (s) {
                _sort = s;
                _reload();
              },
            ),
          ),
          const SizedBox(height: VelaSpace.s6),
          Expanded(
            child: _list.error != null && items.isEmpty
                ? LoadError(error: _list.error!, onRetry: _list.reset)
                : _list.isEmpty
                    ? const EmptyNote(title: 'Nincs előadó', text: 'A zenetárban még nincs album, ezért előadó sincs.')
                    : Row(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                        Expanded(
                          child: LayoutBuilder(builder: (context, box) {
                            _columns = math.max(2, ((box.maxWidth + _gap) / (170 + _gap)).floor());
                            final itemW = (box.maxWidth - _gap * (_columns - 1)) / _columns;
                            final image = math.min(itemW, 160.0);
                            _rowExtent = image + 58;
                            return NotificationListener<ScrollNotification>(
                              onNotification: _onScroll,
                              child: CustomScrollView(controller: _scroll, slivers: [
                                SliverGrid(
                                  gridDelegate: SliverGridDelegateWithFixedCrossAxisCount(
                                    crossAxisCount: _columns,
                                    mainAxisSpacing: _rowGap,
                                    crossAxisSpacing: _gap,
                                    mainAxisExtent: _rowExtent,
                                  ),
                                  delegate: SliverChildBuilderDelegate((context, i) => ArtistCard(artist: items[i], image: image), childCount: items.length),
                                ),
                                SliverToBoxAdapter(
                                  child: Padding(
                                    padding: const EdgeInsets.symmetric(vertical: VelaSpace.s6),
                                    child: Center(
                                      child: _list.loading
                                          ? SizedBox.square(dimension: 22, child: CircularProgressIndicator(strokeWidth: 2, color: c.textSecondary))
                                          : _list.error != null
                                              ? TextButton(onPressed: _list.more, child: const Text('Hiba történt – újra'))
                                              : const SizedBox(),
                                    ),
                                  ),
                                ),
                              ]),
                            );
                          }),
                        ),
                        if (letters.isNotEmpty) ...[
                          const SizedBox(width: VelaSpace.s3),
                          _LetterBar(letters: letters, current: _letter, onTap: _jump),
                        ],
                      ]),
          ),
        ]);
      },
    );
  }
}

/// Egy előadó kerek képpel (a legjobb albuma borítója), névvel, albumszámmal.
class ArtistCard extends ConsumerStatefulWidget {
  const ArtistCard({super.key, required this.artist, required this.image});
  final ArtistSummary artist;
  final double image;

  @override
  ConsumerState<ArtistCard> createState() => _ArtistCardState();
}

class _ArtistCardState extends ConsumerState<ArtistCard> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final a = widget.artist;
    return ContextMenuArea(
      target: () => MenuTarget(load: () => ref.read(artistTracksProvider(a.id).future), from: PlayingFrom(a.name, 'előadó')),
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        onEnter: (_) => setState(() => _hover = true),
        onExit: (_) => setState(() => _hover = false),
        child: Semantics(
          button: true,
          label: '${a.name}, ${a.albumCount} album',
          child: GestureDetector(
            onTap: () => ref.read(navProvider.notifier).go(ArtistDest(a.id)),
            onDoubleTap: () => playArtist(ref, a.id, a.name),
            child: Column(children: [
              AnimatedSlide(
                duration: VelaMotion.base,
                curve: VelaMotion.standard,
                offset: Offset(0, _hover ? -0.03 : 0),
                child: Container(
                  decoration: const BoxDecoration(shape: BoxShape.circle, boxShadow: [BoxShadow(color: Color(0x99000000), blurRadius: 44, offset: Offset(0, 20), spreadRadius: -14)]),
                  child: CoverBox(image: ref.watch(coverImageProvider((a.cover, 256))), size: widget.image, radius: widget.image / 2),
                ),
              ),
              const SizedBox(height: VelaSpace.s3),
              Text(a.name, maxLines: 1, overflow: TextOverflow.ellipsis, textAlign: TextAlign.center, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
              Text('${a.albumCount} album', style: VelaTypography.meta.copyWith(color: c.textSecondary)),
            ]),
          ),
        ),
      ),
    );
  }
}

class _LetterBar extends StatelessWidget {
  const _LetterBar({required this.letters, required this.current, required this.onTap});
  final List<ArtistLetter> letters;
  final String? current;
  final ValueChanged<ArtistLetter> onTap;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return SizedBox(
      width: 22,
      child: SingleChildScrollView(
        child: Column(children: [
          for (final l in letters)
            Semantics(
              button: true,
              label: '${l.letter} betű, ${l.count} előadó',
              child: InkWell(
                onTap: () => onTap(l),
                borderRadius: BorderRadius.circular(6),
                child: SizedBox(
                  height: 18,
                  child: Center(
                    child: Text(
                      l.letter,
                      style: VelaTypography.mono.copyWith(fontSize: 11, fontWeight: FontWeight.w500, color: l.letter == current ? c.brandAmber : c.textMuted),
                    ),
                  ),
                ),
              ),
            ),
        ]),
      ),
    );
  }
}

/// Egy előadó oldala: kép, név, összesítő, lejátszás; a számai és az albumai.
class ArtistPage extends ConsumerWidget {
  const ArtistPage({super.key, required this.dest});
  final ArtistDest dest;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final detail = ref.watch(artistDetailProvider(dest.id));
    return switch (detail) {
      AsyncValue(:final value?) => _Artist(detail: value),
      AsyncError(:final error) => LoadError(error: error, onRetry: () => ref.invalidate(artistDetailProvider(dest.id))),
      _ => const Center(child: SizedBox.square(dimension: 24, child: CircularProgressIndicator(strokeWidth: 2))),
    };
  }
}

class _Artist extends ConsumerStatefulWidget {
  const _Artist({required this.detail});
  final ArtistDetail detail;

  @override
  ConsumerState<_Artist> createState() => _ArtistState();
}

/// Az előadó oldala (E1 · Borítófény): kerek kép a borító fényével, név, műfajok, összesítő,
/// gombok; a Top 5 (a legnépszerűbb számai) és mellette a videóklippek, ha vannak; a hasonló
/// előadók; a diszkográfia típusonként vízszintes sávokban (D3); végül az összes szám
/// rendezhetően (S2), lenyitva.
class _ArtistState extends ConsumerState<_Artist> {
  bool _allSongs = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final a = widget.detail.artist;
    final albums = widget.detail.albums;
    final tracks = ref.watch(artistTracksProvider(a.id));
    final list = tracks.value ?? const <Track>[];
    final totalMs = list.fold<int>(0, (s, t) => s + (t.durationMs ?? 0));
    final glow = a.cover == null ? null : ref.watch(serverCoverColorProvider(a.cover!)).value;
    final from = PlayingFrom(a.name, 'előadó');
    void play({int start = 0, bool shuffle = false}) => ref.read(playerProvider.notifier).playTracks(list, start: start, from: from, shuffle: shuffle);

    final genres = <String>{
      for (final al in albums)
        if (al.genre case final g? when g.trim().isNotEmpty) g.trim(),
    }.take(3).toList();
    final years = [for (final al in albums) ?al.year];
    final span = years.isEmpty
        ? null
        : (years.reduce(math.min) == years.reduce(math.max) ? '${years.first}' : '${years.reduce(math.min)}–${years.reduce(math.max)}');

    Widget stat(String value, String label) => Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Text(value, style: VelaTypography.title.copyWith(color: c.textPrimary)),
          Text(label.toUpperCase(), style: VelaTypography.labelCaps.copyWith(color: c.textMuted, fontSize: 10)),
        ]);

    final header = LayoutBuilder(builder: (context, box) {
      final wide = box.maxWidth >= 900;
      final size = wide ? 200.0 : 150.0;
      return Stack(clipBehavior: Clip.none, children: [
        Row(crossAxisAlignment: CrossAxisAlignment.center, children: [
          Container(
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              // Borítófény: a kép mögött a legújabb borító színének fénye (nem doboz, hogy a lista
              // széle ne vágja el).
              boxShadow: [
                BoxShadow(color: (glow ?? Colors.black).withValues(alpha: 0.65), blurRadius: 70, offset: const Offset(0, 30), spreadRadius: -16),
                if (glow != null) BoxShadow(color: glow.withValues(alpha: 0.4), blurRadius: 110, spreadRadius: 6),
              ],
            ),
            child: CoverBox(image: ref.watch(coverImageProvider((a.cover, 512))), size: size, radius: size / 2),
          ),
          const SizedBox(width: 36),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
              Text('ELŐADÓ', style: VelaTypography.labelCaps.copyWith(color: const Color(0xFFD4D4D8))),
              const SizedBox(height: VelaSpace.s2),
              Text(a.name, maxLines: 2, overflow: TextOverflow.ellipsis, style: VelaTypography.hero.copyWith(color: c.textPrimary, fontSize: wide ? 58 : 42)),
              if (genres.isNotEmpty) ...[
                const SizedBox(height: VelaSpace.s3),
                Wrap(spacing: 6, runSpacing: 6, children: [for (final g in genres) _Pill(g)]),
              ],
              const SizedBox(height: VelaSpace.s4),
              Wrap(spacing: VelaSpace.s6, runSpacing: VelaSpace.s3, children: [
                stat('${a.albumCount}', 'album'),
                stat('${tracks.hasValue ? list.length : a.trackCount}', 'szám'),
                if (totalMs > 0) stat(formatLongDuration(totalMs), 'hossz'),
                if (span != null) stat(span, 'évek'),
              ]),
            ]),
          ),
        ]),
      ]);
    });

    final actions = Row(children: [
      VelaPlayButton(playing: false, size: 56, onPressed: list.isEmpty ? null : play),
      const SizedBox(width: 14),
      VelaIconButton(icon: VelaIcons.shuffle, label: 'Keverve', size: 46, onPressed: list.isEmpty ? null : () => play(shuffle: true)),
      const SizedBox(width: 10),
      _PillButton(label: 'Rádió', onPressed: () => startRadio(ref, artistId: a.id, name: a.name)),
    ]);

    // Top 5: a legnépszerűbb számai; ha még senki nem hallgatta, az első öt szám.
    final top = ref.watch(artistTopTracksProvider(a.id)).value ?? const <Track>[];
    final five = top.isNotEmpty ? top : list.take(5).toList();
    final topPanel = Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      _SectionTitle(top.isNotEmpty ? 'Top 5' : 'Számok', trailing: top.isNotEmpty ? 'az előadó legnépszerűbb számai' : null),
      const SizedBox(height: VelaSpace.s2),
      if (five.isEmpty && !tracks.hasValue)
        const Padding(padding: EdgeInsets.all(VelaSpace.s6), child: Center(child: SizedBox.square(dimension: 22, child: CircularProgressIndicator(strokeWidth: 2))))
      else if (five.isEmpty)
        const EmptyNote(title: 'Nincs száma', text: 'Ennek az előadónak még nincs száma a zenetárban.')
      else
        GlassPanel(
          padding: const EdgeInsets.all(VelaSpace.s2),
          child: Column(children: [
            for (final (i, t) in five.indexed)
              TrackRow(
                key: ValueKey(('top', t.id)),
                track: t,
                number: i + 1,
                showAlbum: false,
                showAnalysis: false,
                onPlay: () => ref.read(playerProvider.notifier).playTracks(five, start: i, from: from),
              ),
          ]),
        ),
    ]);
    final videos = ref.watch(artistVideosProvider(a.id)).value ?? const <Video>[];
    final clips = videos.isEmpty
        ? null
        : Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            _SectionTitle('Videóklippek', trailing: '${videos.length} videó'),
            const SizedBox(height: VelaSpace.s4),
            _Shelf(height: 230, children: [for (final v in videos) VideoCard(video: v, width: 240)]),
          ]);
    final topRow = LayoutBuilder(builder: (context, box) {
      if (clips == null) return topPanel;
      if (box.maxWidth < 1100) return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [topPanel, const SizedBox(height: VelaSpace.s8), clips]);
      return Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Expanded(child: topPanel),
        const SizedBox(width: VelaSpace.s6),
        SizedBox(width: 2 * 240 + VelaSpace.s5, child: clips),
      ]);
    });

    final songs = Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      _SectionTitle('Összes szám', trailing: tracks.hasValue ? '${list.length} szám' : null),
      const SizedBox(height: VelaSpace.s2),
      switch (tracks) {
        AsyncError(:final error) => LoadError(error: error, onRetry: () => ref.invalidate(artistTracksProvider(a.id))),
        AsyncValue(hasValue: true) when list.isEmpty => const EmptyNote(title: 'Nincs száma', text: 'Ennek az előadónak még nincs száma a zenetárban.'),
        AsyncValue(hasValue: true) => GlassPanel(
            padding: const EdgeInsets.all(VelaSpace.s2),
            child: SortableTracks(tracks: list, onPlay: (ordered, start) => ref.read(playerProvider.notifier).playTracks(ordered, start: start, from: from)),
          ),
        _ => const Padding(padding: EdgeInsets.all(VelaSpace.s6), child: Center(child: SizedBox.square(dimension: 22, child: CircularProgressIndicator(strokeWidth: 2)))),
      },
    ]);

    // D3: típusonként egy-egy vízszintes sáv, a legújabb elöl.
    final rows = <Widget>[
      for (final g in ReleaseGroup.values)
        if ([...albums.where((al) => al.releaseType.group == g)]..sort((x, y) => (y.year ?? 0).compareTo(x.year ?? 0)) case final l when l.isNotEmpty)
          _AlbumShelf(title: g.title, albums: l),
      if (widget.detail.appearsOn.isNotEmpty) _AlbumShelf(title: 'Közreműködik', albums: widget.detail.appearsOn),
    ];

    final similar = ref.watch(similarArtistsProvider(a.id)).value ?? const <ArtistSummary>[];

    return ListView(padding: const EdgeInsets.only(bottom: VelaSpace.s8), children: [
      const SizedBox(height: VelaSpace.s4),
      header,
      const SizedBox(height: VelaSpace.s6),
      actions,
      const SizedBox(height: VelaSpace.s8),
      topRow,
      if (similar.isNotEmpty) ...[
        const SizedBox(height: VelaSpace.s8),
        const _SectionTitle('Hasonló előadók'),
        const SizedBox(height: VelaSpace.s4),
        _Shelf(height: 204, children: [for (final s in similar) SizedBox(width: 140, child: ArtistCard(artist: s, image: 140))]),
      ],
      for (final r in rows) ...[const SizedBox(height: VelaSpace.s8), r],
      const SizedBox(height: VelaSpace.s8),
      if (_allSongs)
        songs
      else if (list.length > five.length || top.isNotEmpty)
        Center(
          child: _PillButton(label: 'Összes szám (${tracks.hasValue ? list.length : a.trackCount})', onPressed: () => setState(() => _allSongs = true)),
        ),
    ]);
  }
}

class _SectionTitle extends StatelessWidget {
  const _SectionTitle(this.text, {this.trailing, this.onTrailing});
  final String text;
  final String? trailing;
  final VoidCallback? onTrailing;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final t = trailing;
    return Row(crossAxisAlignment: CrossAxisAlignment.baseline, textBaseline: TextBaseline.alphabetic, children: [
      Expanded(child: Text(text, style: VelaTypography.title.copyWith(color: c.textPrimary))),
      if (t != null)
        onTrailing == null
            ? Text(t, style: VelaTypography.meta.copyWith(color: c.textMuted))
            : TextButton(onPressed: onTrailing, style: TextButton.styleFrom(foregroundColor: c.textSecondary), child: Text(t)),
    ]);
  }
}

/// Vízszintesen görgethető sáv (egérgörgővel is).
class _Shelf extends StatefulWidget {
  const _Shelf({required this.height, required this.children});
  final double height;
  final List<Widget> children;

  @override
  State<_Shelf> createState() => _ShelfState();
}

class _ShelfState extends State<_Shelf> {
  final _scroll = ScrollController();

  @override
  void dispose() {
    _scroll.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => SizedBox(
        height: widget.height,
        child: ListView.separated(
          controller: _scroll,
          scrollDirection: Axis.horizontal,
          itemCount: widget.children.length,
          separatorBuilder: (_, _) => const SizedBox(width: VelaSpace.s5),
          itemBuilder: (_, i) => Align(alignment: Alignment.topLeft, child: widget.children[i]),
        ),
      );
}

/// Egy kiadástípus albumai egy vízszintes sávban; az „Összes” rácsba nyitja ki.
class _AlbumShelf extends ConsumerStatefulWidget {
  const _AlbumShelf({required this.title, required this.albums});
  final String title;
  final List<AlbumSummary> albums;

  @override
  ConsumerState<_AlbumShelf> createState() => _AlbumShelfState();
}

class _AlbumShelfState extends ConsumerState<_AlbumShelf> {
  bool _all = false;
  static const _w = 160.0;

  @override
  Widget build(BuildContext context) {
    final nav = ref.read(navProvider.notifier);
    Widget card(AlbumSummary al) => SizedBox(
          width: _w,
          child: AlbumCard(album: al, onOpen: () => nav.go(AlbumDest(al.id)), onPlay: () => playAlbum(ref, al.id)),
        );
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      _SectionTitle(
        widget.title,
        trailing: widget.albums.length > 4 ? (_all ? 'Kevesebb' : 'Összes (${widget.albums.length}) ›') : '${widget.albums.length}',
        onTrailing: widget.albums.length > 4 ? () => setState(() => _all = !_all) : null,
      ),
      const SizedBox(height: VelaSpace.s3),
      if (_all)
        Wrap(spacing: VelaSpace.s5, runSpacing: VelaSpace.s5, children: [for (final al in widget.albums) card(al)])
      else
        _Shelf(height: _w + 88, children: [for (final al in widget.albums) card(al)]),
    ]);
  }
}

class _Pill extends StatelessWidget {
  const _Pill(this.text);
  final String text;

  @override
  Widget build(BuildContext context) => Container(
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 3),
        decoration: BoxDecoration(color: const Color(0x1FFFFFFF), borderRadius: BorderRadius.circular(VelaRadius.pill)),
        child: Text(text, style: VelaTypography.meta.copyWith(color: const Color(0xFFD4D4D8))),
      );
}

class _PillButton extends StatelessWidget {
  const _PillButton({required this.label, required this.onPressed});
  final String label;
  final VoidCallback onPressed;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return OutlinedButton(
      onPressed: onPressed,
      style: OutlinedButton.styleFrom(
        foregroundColor: c.textPrimary,
        side: BorderSide(color: c.borderSubtle),
        backgroundColor: const Color(0x14FFFFFF),
        shape: const StadiumBorder(),
        minimumSize: const Size(0, 46),
        padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s5),
      ),
      child: Text(label, style: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w600)),
    );
  }
}
