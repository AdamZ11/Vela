/// Gyűjteményem: a részek listája (Lejátszási listák, Albumok, Számok, Videók, Előadók, Mixek
/// és rádió, Mappák), mindegyik a saját oldalán nyílik. Az albumok kétoszlopos
/// rácsban vagy listában, rendezéssel; minden fokozatosan töltődik görgetéskor.
library;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart' hide Page;
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../actions/track_sheet.dart';
import '../shell/nav.dart';
import '../videos/videos_page.dart' show VideosPage;
import '../widgets.dart';
import 'album_grid.dart';
import 'artist_page.dart';
import 'folder_page.dart';
import '../home/home_page.dart' show MixCard;
import 'playlist_page.dart';

enum LibraryTab {
  lists('Lejátszási listák', VelaIcons.list),
  albums('Albumok', VelaIcons.disc),
  tracks('Számok', VelaIcons.note),
  videos('Videók', VelaIcons.monitor),
  artists('Előadók', VelaIcons.artist),
  mixes('Mixek és rádió', VelaIcons.sparkle),
  folders('Mappák', VelaIcons.folder);

  const LibraryTab(this.label, this.icon);
  final String label;
  final VelaIcons icon;
}

/// Ezres tagolás szóközzel (2 433).
String _grouped(int n) => n.toString().replaceAllMapped(RegExp(r'\B(?=(\d{3})+$)'), (_) => ' ');

/// Az utoljára megnyitott rész (a fiók váltásakor törlődik).
final libraryTabProvider = NotifierProvider<_TabNotifier, LibraryTab>(_TabNotifier.new);

class _TabNotifier extends Notifier<LibraryTab> {
  @override
  LibraryTab build() => LibraryTab.albums;
  void set(LibraryTab t) => state = t;
}

/// A Gyűjteményem egy részének megnyitása (a Videók és a Mixek a saját oldalukra visznek).
void openLibrarySection(WidgetRef ref, LibraryTab tab) {
  ref.read(libraryTabProvider.notifier).set(tab);
  switch (tab) {
    case LibraryTab.videos:
      openPage(ref, const VideosPage(), tab: ShellTab.library);
    case LibraryTab.mixes:
      rootNavigatorKey.currentState?.popUntil((r) => r.isFirst);
      ref.read(shellTabProvider.notifier).select(ShellTab.discover);
    default:
      openPage(ref, _Section(tab: tab), tab: ShellTab.library);
  }
}

/// Gyűjteményem (az ötletoldal szerint): a részek listája ikonnal és darabszámmal, alatta a
/// nemrég hozzáadott albumok.
class LibraryPage extends ConsumerWidget {
  const LibraryPage({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    ref.watch(libraryEpochProvider);
    final stats = ref.watch(serverInfoProvider).value?.library;
    final videos = ref.watch(videosProvider).value;
    final added = ref.watch(homeProvider).value?.recentlyAdded ?? const <AlbumSummary>[];
    String? count(LibraryTab t) => switch (t) {
          LibraryTab.albums => stats == null ? null : _grouped(stats.albums),
          LibraryTab.tracks => stats == null ? null : _grouped(stats.tracks),
          LibraryTab.artists => stats == null ? null : _grouped(stats.artists),
          LibraryTab.videos => videos == null ? null : '${videos.length}',
          _ => null,
        };
    return Scaffold(
      backgroundColor: Colors.transparent,
      body: PageGlow(
        color: const Color(0xFF3F5FA8),
        child: SafeArea(
          bottom: false,
          child: LayoutBuilder(builder: (context, box) {
            final w = (box.maxWidth - 2 * pageMargin - 14) / 2;
            return ListView(padding: EdgeInsets.zero, children: [
              Padding(
                padding: const EdgeInsets.fromLTRB(pageMargin, 14, pageMargin, 8),
                child: Text('Gyűjteményem', style: VelaTypography.h1.copyWith(fontSize: 30, color: c.textPrimary)),
              ),
              for (final t in LibraryTab.values)
                InkWell(
                  onTap: () => openLibrarySection(ref, t),
                  child: Container(
                    padding: const EdgeInsets.symmetric(vertical: 13),
                    margin: const EdgeInsets.symmetric(horizontal: pageMargin),
                    decoration: BoxDecoration(border: Border(bottom: BorderSide(color: c.borderSubtle))),
                    child: Row(children: [
                      VelaSvgIcon(t.icon, size: 21, color: c.brandAmber),
                      const SizedBox(width: 14),
                      Expanded(child: Text(t.label, style: VelaTypography.bodyLg.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary))),
                      if (count(t) case final n?) Text(n, style: VelaTypography.mono.copyWith(fontSize: 12, color: c.textMuted)),
                      const SizedBox(width: 8),
                      VelaSvgIcon(VelaIcons.chevronRight, size: 18, color: c.textMuted),
                    ]),
                  ),
                ),
              if (added.isNotEmpty) ...[
                const SectionTitle('Nemrég hozzáadott'),
                Padding(
                  padding: const EdgeInsets.symmetric(horizontal: pageMargin),
                  child: Wrap(spacing: 14, runSpacing: 16, children: [for (final a in added.take(4)) AlbumCard(album: a, size: w)]),
                ),
              ],
              const BottomGap(),
            ]);
          }),
        ),
      ),
    );
  }
}

/// A Gyűjteményem egy része a saját oldalán (vissza a listához).
class _Section extends ConsumerWidget {
  const _Section({required this.tab});
  final LibraryTab tab;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    ref.watch(libraryEpochProvider);
    return Scaffold(
      backgroundColor: Colors.transparent,
      body: PageGlow(
        color: const Color(0xFF3F5FA8),
        child: SafeArea(
          bottom: false,
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            const BackRow(),
            Padding(
              padding: const EdgeInsets.fromLTRB(pageMargin, 0, pageMargin, 8),
              child: Text(tab.label, style: VelaTypography.h1.copyWith(fontSize: 28, color: c.textPrimary)),
            ),
            Expanded(
              child: switch (tab) {
                LibraryTab.albums => const _Albums(),
                LibraryTab.artists => const _Artists(),
                LibraryTab.tracks => const _Tracks(),
                LibraryTab.folders => const FolderList(path: null),
                _ => const _Lists(),
              },
            ),
          ]),
        ),
      ),
    );
  }
}

/// Egy fokozatosan töltődő lista állapota (a fülön belül megmarad).
mixin _Paged<T, W extends ConsumerStatefulWidget> on ConsumerState<W> {
  late PagedList<T> list = _make();

  Future<Page<T>> fetch(VelaClient api, int offset, int limit);

  PagedList<T> _make() {
    final l = PagedList<T>((offset, limit) async {
      try {
        return await fetch(ref.read(apiProvider), offset, limit);
      } catch (e) {
        ref.read(connectionProvider.notifier).reportFailure(e);
        rethrow;
      }
    }, pageSize: 60);
    l.addListener(_changed);
    l.more();
    return l;
  }

  void _changed() {
    if (mounted) setState(() {});
  }

  void reload() {
    final old = list;
    setState(() => list = _make());
    old.dispose();
  }

  @override
  void dispose() {
    list.dispose();
    super.dispose();
  }

  bool onScroll(ScrollNotification n) {
    if (n.metrics.pixels > n.metrics.maxScrollExtent - 900) list.more();
    return false;
  }

  /// A lista alja: töltés, hiba vagy semmi.
  Widget footer() {
    if (list.error != null) {
      return Padding(
        padding: const EdgeInsets.only(top: 24),
        child: LoadError(error: list.error!, onRetry: list.more),
      );
    }
    if (list.loading) return const Loading();
    return const BottomGap();
  }
}

class _Albums extends ConsumerStatefulWidget {
  const _Albums();
  @override
  ConsumerState<_Albums> createState() => _AlbumsState();
}

class _AlbumsState extends ConsumerState<_Albums> with _Paged<AlbumSummary, _Albums> {
  /// A kiadás típusa szerinti szűrő; üresen minden kiadás.
  ReleaseGroup? _release;

  @override
  Future<Page<AlbumSummary>> fetch(VelaClient api, int offset, int limit) =>
      api.albums(sort: ref.read(albumPrefsProvider).sort.name, release: _release, limit: limit, offset: offset);

  Future<void> _sortSheet() async {
    final current = ref.read(albumPrefsProvider).sort;
    final chosen = await showVelaSheet<AlbumSort>(
      context,
      builder: (context) => Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(pageMargin, 0, pageMargin, 8),
            child: Text('Rendezés', style: VelaTypography.title.copyWith(fontSize: 19, color: context.vela.textPrimary)),
          ),
          for (final s in AlbumSort.values)
            SheetItem(icon: s == current ? VelaIcons.check : VelaIcons.list, label: s.label, onTap: () => Navigator.of(context).pop(s)),
          const SizedBox(height: 8),
        ],
      ),
    );
    if (chosen == null || chosen == current) return;
    await ref.read(albumPrefsProvider.notifier).setSort(chosen);
    reload();
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final prefs = ref.watch(albumPrefsProvider);
    ref.listen(libraryEpochProvider, (_, _) => reload());
    if (list.isEmpty && _release == null) return const _EmptyLibrary();
    return NotificationListener<ScrollNotification>(
      onNotification: onScroll,
      child: RefreshIndicator(
        onRefresh: () async => reload(),
        child: CustomScrollView(
          slivers: [
            SliverToBoxAdapter(
              child: SingleChildScrollView(
                scrollDirection: Axis.horizontal,
                padding: const EdgeInsets.fromLTRB(pageMargin, 2, pageMargin, 0),
                child: FilterChips<ReleaseGroup?>(
                  options: [(null, 'Minden kiadás'), for (final g in ReleaseGroup.values) (g, g.title)],
                  selected: _release,
                  onSelected: (g) {
                    _release = g;
                    reload();
                  },
                ),
              ),
            ),
            SliverToBoxAdapter(
              child: Padding(
                padding: const EdgeInsets.fromLTRB(pageMargin, 6, 10, 8),
                child: Row(
                  children: [
                    Flexible(
                      child: GestureDetector(
                        onTap: _sortSheet,
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Flexible(
                              child: Text(
                                prefs.sort.label,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: VelaTypography.body.copyWith(color: c.textSecondary),
                              ),
                            ),
                            const SizedBox(width: 4),
                            VelaSvgIcon(VelaIcons.chevronDown, size: 16, color: c.textSecondary),
                          ],
                        ),
                      ),
                    ),
                    const SizedBox(width: 12),
                    if (list.total != null) Text('${list.total} ${_release == ReleaseGroup.eps ? 'kiadás' : 'album'}', style: VelaTypography.bodySm.copyWith(color: c.textMuted)),
                    TopIcon(
                      prefs.view == AlbumView.grid ? VelaIcons.list : VelaIcons.grid,
                      tooltip: prefs.view == AlbumView.grid ? 'Listanézet' : 'Rácsnézet',
                      color: c.textSecondary,
                      onPressed: () => ref.read(albumPrefsProvider.notifier).setView(prefs.view == AlbumView.grid ? AlbumView.list : AlbumView.grid),
                    ),
                  ],
                ),
              ),
            ),
            if (list.isEmpty)
              const SliverToBoxAdapter(child: EmptyNote(title: 'Nincs ilyen kiadás', text: 'Ebből a fajtából nincs a zenetárban. Válassz másikat.'))
            else if (prefs.view == AlbumView.grid)
              AlbumGridSliver(albums: list.items)
            else
              SliverList.builder(
                itemCount: list.items.length,
                itemBuilder: (_, i) => AlbumRow(album: list.items[i]),
              ),
            SliverToBoxAdapter(child: footer()),
          ],
        ),
      ),
    );
  }
}

class _Artists extends ConsumerStatefulWidget {
  const _Artists();
  @override
  ConsumerState<_Artists> createState() => _ArtistsState();
}

class _ArtistsState extends ConsumerState<_Artists> with _Paged<ArtistSummary, _Artists> {
  @override
  Future<Page<ArtistSummary>> fetch(VelaClient api, int offset, int limit) => api.artists(sort: 'name', limit: limit, offset: offset);

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    if (list.isEmpty) return const _EmptyLibrary();
    return NotificationListener<ScrollNotification>(
      onNotification: onScroll,
      child: ListView.builder(
        itemCount: list.items.length + 1,
        itemBuilder: (_, i) {
          if (i == list.items.length) return footer();
          final a = list.items[i];
          return InkWell(
            onTap: () => openPage(ref, ArtistPage(id: a.id, name: a.name)),
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: pageMargin, vertical: 8),
              child: Row(
                children: [
                  Cover(a.cover, size: 56, round: true),
                  const SizedBox(width: 14),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          a.name,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: VelaTypography.bodyLg.copyWith(fontWeight: FontWeight.w500, color: c.textPrimary),
                        ),
                        Text('${a.albumCount} album · ${a.trackCount} szám', style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
                      ],
                    ),
                  ),
                  VelaSvgIcon(VelaIcons.chevronRight, size: 18, color: c.textMuted),
                ],
              ),
            ),
          );
        },
      ),
    );
  }
}

class _Tracks extends ConsumerStatefulWidget {
  const _Tracks();
  @override
  ConsumerState<_Tracks> createState() => _TracksState();
}

class _TracksState extends ConsumerState<_Tracks> with _Paged<Track, _Tracks> {
  @override
  Future<Page<Track>> fetch(VelaClient api, int offset, int limit) => api.tracks(sort: 'title', limit: limit, offset: offset);

  @override
  Widget build(BuildContext context) {
    if (list.isEmpty) return const _EmptyLibrary();
    const from = PlayingFrom('Dalok', 'dalok');
    final player = ref.read(playerProvider.notifier);
    return NotificationListener<ScrollNotification>(
      onNotification: onScroll,
      child: ListView.builder(
        itemCount: list.items.length + 1,
        itemBuilder: (_, i) => i == list.items.length
            ? footer()
            : TrackTile(
                track: list.items[i],
                from: from,
                onPlay: () => player.playTracks(list.items, start: i, from: from),
              ),
      ),
    );
  }
}

/// Listák (L1): felül „Neked készült” (Kedvenc dalok, napi mixek) vízszintesen, alatta a saját
/// listák két oszlopban, borítómozaikkal, rendezhetően; elöl „Új lista”.
class _Lists extends ConsumerStatefulWidget {
  const _Lists();

  @override
  ConsumerState<_Lists> createState() => _ListsState();
}

enum _ListSort {
  updated('Legutóbb módosított'),
  name('Név'),
  tracks('Számok száma');

  const _ListSort(this.label);
  final String label;
}

class _ListsState extends ConsumerState<_Lists> {
  _ListSort _sort = _ListSort.updated;

  Future<void> _pickSort() async {
    final c = context.vela;
    final picked = await showVelaSheet<_ListSort>(
      context,
      builder: (context) => Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        for (final s in _ListSort.values)
          InkWell(
            onTap: () => Navigator.of(context).pop(s),
            child: SizedBox(
              height: 50,
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: pageMargin),
                child: Align(
                  alignment: Alignment.centerLeft,
                  child: Text(s.label, style: VelaTypography.bodyLg.copyWith(color: s == _sort ? c.actionAccentText : c.textPrimary)),
                ),
              ),
            ),
          ),
        const SizedBox(height: 8),
      ]),
    );
    if (picked != null && mounted) setState(() => _sort = picked);
  }

  Future<void> _create() async {
    final p = await showPlaylistNameDialog(context);
    if (p != null) openPage(ref, PlaylistPage(id: p.id));
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final async = ref.watch(playlistsProvider);
    final favCount = ref.watch(favoritesProvider).value?.tracks.length;
    final mixes = ref.watch(discoverProvider).value?.mixes ?? const <MixSummary>[];
    List<PlaylistSummary> sorted(List<PlaylistSummary> l) => [...l]..sort((a, b) => switch (_sort) {
          _ListSort.updated => (b.updatedAt ?? DateTime(0)).compareTo(a.updatedAt ?? DateTime(0)),
          _ListSort.name => a.name.toLowerCase().compareTo(b.name.toLowerCase()),
          _ListSort.tracks => b.trackCount.compareTo(a.trackCount),
        });

    Widget tile({required Widget art, required String title, String? subtitle, required VoidCallback onTap, VoidCallback? onLong, required double w}) =>
        Semantics(
          button: true,
          label: [title, ?subtitle].join(', '),
          child: GestureDetector(
            behavior: HitTestBehavior.opaque,
            onTap: onTap,
            onLongPress: onLong,
            child: SizedBox(
              width: w,
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                art,
                const SizedBox(height: 8),
                Text(title, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodyLg.copyWith(fontWeight: FontWeight.w500, color: c.textPrimary)),
                if (subtitle != null)
                  Text(subtitle, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
              ]),
            ),
          ),
        );

    return RefreshIndicator(
      onRefresh: () => ref.refresh(playlistsProvider.future),
      child: LayoutBuilder(builder: (context, box) {
        const gap = 14.0;
        final cols = box.maxWidth > 600 ? 4 : (box.maxWidth > 440 ? 3 : 2);
        final w = (box.maxWidth - 2 * pageMargin - (cols - 1) * gap) / cols;
        return ListView(
          padding: EdgeInsets.only(bottom: bottomGap(context)),
          children: [
            const SectionTitle('Neked készült', padding: EdgeInsets.fromLTRB(pageMargin, 10, pageMargin, 12)),
            SizedBox(
              height: 214,
              child: ListView(
                scrollDirection: Axis.horizontal,
                padding: const EdgeInsets.symmetric(horizontal: pageMargin),
                children: [
                  tile(
                    w: 150,
                    art: const HeartTile(size: 150, radius: 12),
                    title: 'Kedvenc dalok',
                    subtitle: favCount == null ? 'automatikus' : '$favCount szám',
                    onTap: () => openPage(ref, const FavoritesPage()),
                  ),
                  for (final m in mixes) ...[const SizedBox(width: 14), MixCard(mix: m)],
                ],
              ),
            ),
            Padding(
              padding: const EdgeInsets.fromLTRB(pageMargin, 18, pageMargin - 6, 10),
              child: Row(children: [
                Text('Saját listák', maxLines: 1, style: VelaTypography.title.copyWith(fontSize: 20, color: c.textPrimary)),
                const SizedBox(width: 12),
                Expanded(
                  child: Align(
                    alignment: Alignment.centerRight,
                    child: TextButton(
                      onPressed: _pickSort,
                      style: TextButton.styleFrom(foregroundColor: c.textSecondary),
                      child: Text(_sort.label, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
                    ),
                  ),
                ),
              ]),
            ),
            ...switch (async) {
              AsyncData(:final value) => [
                Padding(
                  padding: const EdgeInsets.symmetric(horizontal: pageMargin),
                  child: Wrap(spacing: gap, runSpacing: 18, children: [
                    tile(
                      w: w,
                      art: Container(
                        width: w,
                        height: w,
                        decoration: BoxDecoration(borderRadius: BorderRadius.circular(12), border: Border.all(color: const Color(0x38FFFFFF), width: 1.5)),
                        alignment: Alignment.center,
                        child: VelaSvgIcon(VelaIcons.plus, size: 28, color: c.textSecondary),
                      ),
                      title: 'Új lista',
                      onTap: _create,
                    ),
                    for (final p in sorted(value))
                      tile(
                        w: w,
                        art: CoverMosaic(covers: p.covers, size: w, radius: 12),
                        title: p.name,
                        subtitle: '${p.trackCount} szám${p.durationMs > 0 ? ' · ${longDuration(p.durationMs)}' : ''}',
                        onTap: () => openPage(ref, PlaylistPage(id: p.id)),
                        onLong: () => showTrackSheet(
                          context,
                          ref,
                          TrackTarget.withClient(
                            ref,
                            (api) => TrackTarget(
                              title: p.name,
                              subtitle: 'Lejátszási lista · ${p.trackCount} szám',
                              covers: p.covers,
                              load: () async => [for (final i in (await api.playlist(p.id)).items) i.track],
                              from: PlayingFrom(p.name, 'lista'),
                            ),
                          ),
                        ),
                      ),
                  ]),
                ),
              ],
              AsyncError(:final error) => [LoadError(error: error, onRetry: () => ref.invalidate(playlistsProvider))],
              _ => [const Loading()],
            },
          ],
        );
      }),
    );
  }
}

/// A zenetár még üres: a jel szaggatott rajza és a teendő.
class _EmptyLibrary extends StatelessWidget {
  const _EmptyLibrary();

  @override
  Widget build(BuildContext context) => const SingleChildScrollView(
    child: EmptyNote(title: 'A zenetár még üres', text: 'A szerver még nem olvasott be zenét. Zenemappát a webes adminban lehet hozzáadni.'),
  );
}
