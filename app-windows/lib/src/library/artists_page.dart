import 'dart:math' as math;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../shell/nav.dart';
import 'home_page.dart' show playAlbum;
import 'track_menu.dart';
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

class _ArtistState extends ConsumerState<_Artist> {
  bool _all = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final a = widget.detail.artist;
    final tracks = ref.watch(artistTracksProvider(a.id));
    final list = tracks.value ?? const <Track>[];
    final totalMs = list.fold<int>(0, (s, t) => s + (t.durationMs ?? 0));
    final glow = a.cover == null ? null : ref.watch(serverCoverColorProvider(a.cover!)).value;
    final from = PlayingFrom(a.name, 'előadó');
    void play({int start = 0, bool shuffle = false}) => ref.read(playerProvider.notifier).playTracks(list, start: start, from: from, shuffle: shuffle);

    final header = LayoutBuilder(builder: (context, box) {
      final size = box.maxWidth >= 900 ? 210.0 : 150.0;
      return Row(crossAxisAlignment: CrossAxisAlignment.end, children: [
        Container(
          decoration: BoxDecoration(
            shape: BoxShape.circle,
            boxShadow: [BoxShadow(color: (glow ?? Colors.black).withValues(alpha: 0.65), blurRadius: 70, offset: const Offset(0, 30), spreadRadius: -16)],
          ),
          child: CoverBox(image: ref.watch(coverImageProvider((a.cover, 512))), size: size, radius: size / 2),
        ),
        const SizedBox(width: 36),
        Expanded(
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text('ELŐADÓ', style: VelaTypography.labelCaps.copyWith(color: const Color(0xFFD4D4D8))),
            const SizedBox(height: VelaSpace.s2),
            Text(a.name, maxLines: 2, overflow: TextOverflow.ellipsis, style: VelaTypography.hero.copyWith(color: c.textPrimary, fontSize: box.maxWidth >= 900 ? 64 : 44)),
            const SizedBox(height: VelaSpace.s2),
            Text(
              [
                '${a.albumCount} album',
                '${tracks.hasValue ? list.length : a.trackCount} szám',
                if (totalMs > 0) formatLongDuration(totalMs),
              ].join(' · '),
              style: VelaTypography.bodyLg.copyWith(color: const Color(0xFFD4D4D8)),
            ),
            const SizedBox(height: VelaSpace.s5),
            Row(children: [
              VelaPlayButton(playing: false, size: 56, onPressed: list.isEmpty ? null : play),
              const SizedBox(width: 14),
              VelaIconButton(icon: VelaIcons.shuffle, label: 'Keverve', size: 46, onPressed: list.isEmpty ? null : () => play(shuffle: true)),
            ]),
          ]),
        ),
      ]);
    });

    final shown = _all ? list : list.take(5).toList();
    final songs = Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Text('Számok', style: VelaTypography.title.copyWith(color: c.textPrimary)),
      const SizedBox(height: VelaSpace.s2),
      switch (tracks) {
        AsyncError(:final error) => LoadError(error: error, onRetry: () => ref.invalidate(artistTracksProvider(a.id))),
        AsyncValue(hasValue: true) => GlassPanel(
            padding: const EdgeInsets.all(VelaSpace.s2),
            child: Column(children: [
              for (final (i, t) in shown.indexed) TrackRow(track: t, number: i + 1, onPlay: () => play(start: i)),
              if (list.length > 5)
                Padding(
                  padding: const EdgeInsets.symmetric(vertical: VelaSpace.s2),
                  child: TextButton(
                    onPressed: () => setState(() => _all = !_all),
                    style: TextButton.styleFrom(foregroundColor: c.textSecondary),
                    child: Text(_all ? 'Kevesebb' : 'Mind a ${list.length} szám'),
                  ),
                ),
            ]),
          ),
        _ => const Padding(padding: EdgeInsets.all(VelaSpace.s6), child: Center(child: SizedBox.square(dimension: 22, child: CircularProgressIndicator(strokeWidth: 2)))),
      },
    ]);

    Widget albumsOf(String title, List<AlbumSummary> albums) => Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Text(title, style: VelaTypography.title.copyWith(color: c.textPrimary)),
          const SizedBox(height: VelaSpace.s3),
          Wrap(spacing: VelaSpace.s5, runSpacing: VelaSpace.s5, children: [
            for (final al in albums)
              SizedBox(
                width: 140,
                child: AlbumCard(album: al, onOpen: () => ref.read(navProvider.notifier).go(AlbumDest(al.id)), onPlay: () => playAlbum(ref, al.id)),
              ),
          ]),
        ]);
    // Külön szakaszban az albumok, a koncertalbumok, az EP-k és kislemezek, végül amin közreműködik.
    final sections = [
      for (final g in ReleaseGroup.values)
        if (widget.detail.albums.where((a) => a.releaseType.group == g).toList() case final list when list.isNotEmpty) albumsOf(g.title, list),
      if (widget.detail.appearsOn.isNotEmpty) albumsOf('Közreműködik', widget.detail.appearsOn),
    ];
    final albums = Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      for (final (i, s) in sections.indexed) ...[if (i > 0) const SizedBox(height: VelaSpace.s6), s],
    ]);

    return LayoutBuilder(builder: (context, box) {
      final wide = box.maxWidth >= 1100;
      return ListView(padding: const EdgeInsets.only(bottom: VelaSpace.s8), children: [
        header,
        const SizedBox(height: VelaSpace.s8),
        if (wide)
          Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Expanded(child: songs),
            const SizedBox(width: VelaSpace.s8),
            SizedBox(width: 468, child: albums),
          ])
        else ...[songs, const SizedBox(height: VelaSpace.s8), albums],
      ]);
    });
  }
}
