import 'dart:math' as math;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../shell/nav.dart';
import 'discover_page.dart' show MixCard;
import 'playlist_widgets.dart';
import 'track_menu.dart';
import 'widgets.dart';

/// „18 szám · 1 óra 24 perc”.
String playlistLine(int count, int durationMs) => [
      '$count szám',
      if (durationMs > 0) formatLongDuration(durationMs),
    ].join(' · ');

/// Egy lista lejátszása (betöltéssel).
Future<void> playPlaylist(WidgetRef ref, PlaylistSummary p, {bool shuffle = false}) async {
  try {
    final detail = await ref.read(playlistDetailProvider(p.id).future);
    ref.read(playerProvider.notifier).playTracks([for (final i in detail.items) i.track], from: PlayingFrom(p.name, 'lista'), shuffle: shuffle);
  } catch (e) {
    ref.read(toastProvider.notifier).show('A lista nem játszható', detail: e is ApiException ? e.message : '$e', tone: ToastTone.error);
  }
}

Future<void> playFavorites(WidgetRef ref, {bool shuffle = false}) async {
  try {
    final tracks = await ref.read(favoriteTracksProvider.future);
    ref.read(playerProvider.notifier).playTracks(tracks, from: const PlayingFrom('Kedvenc dalok', 'lista'), shuffle: shuffle);
  } catch (e) {
    ref.read(toastProvider.notifier).show('A kedvencek nem játszhatók', detail: e is ApiException ? e.message : '$e', tone: ToastTone.error);
  }
}

/// A saját listák rendezése a Listák oldalon.
enum PlaylistSort {
  updated('Legutóbb módosított'),
  name('Név'),
  tracks('Számok száma');

  const PlaylistSort(this.label);
  final String label;
}

final playlistSortProvider = NotifierProvider<PlaylistSortNotifier, PlaylistSort>(PlaylistSortNotifier.new);

class PlaylistSortNotifier extends Notifier<PlaylistSort> {
  @override
  PlaylistSort build() => PlaylistSort.updated;
  void set(PlaylistSort s) => state = s;
}

/// Lejátszási listák (L1): felül „Neked készült” (Kedvenc dalok, napi mixek), alatta a saját
/// listák rácsban, borítómozaikkal, rendezhetően; végül „Új lista”.
class PlaylistsPage extends ConsumerWidget {
  const PlaylistsPage({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final lists = ref.watch(playlistsProvider);
    final favCount = ref.watch(favoritesProvider).value?.tracks.length;
    final mixes = ref.watch(discoverProvider).value?.mixes ?? const <MixSummary>[];
    final sort = ref.watch(playlistSortProvider);
    final nav = ref.read(navProvider.notifier);
    Future<void> create() async {
      final p = await showPlaylistNameDialog(context);
      if (p != null) nav.go(PlaylistDest(p.id));
    }

    List<PlaylistSummary> sorted(List<PlaylistSummary> l) => [...l]..sort((a, b) => switch (sort) {
          PlaylistSort.updated => (b.updatedAt ?? DateTime(0)).compareTo(a.updatedAt ?? DateTime(0)),
          PlaylistSort.name => a.name.toLowerCase().compareTo(b.name.toLowerCase()),
          PlaylistSort.tracks => b.trackCount.compareTo(a.trackCount),
        });

    Widget heading(String text, {Widget? trailing}) => Padding(
          padding: const EdgeInsets.only(bottom: VelaSpace.s4),
          child: Row(children: [Expanded(child: Text(text, style: VelaTypography.title.copyWith(color: c.textPrimary))), ?trailing]),
        );

    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      PageTitle(
        'Lejátszási listák',
        count: lists.value == null ? null : '${lists.value!.length} saját lista',
        trailing: FilledButton.icon(
          onPressed: create,
          style: FilledButton.styleFrom(
            backgroundColor: c.actionPrimary,
            foregroundColor: c.actionOnPrimary,
            shape: const StadiumBorder(),
            padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s5, vertical: VelaSpace.s3),
          ),
          icon: VelaSvgIcon(VelaIcons.plus, size: 16, color: c.actionOnPrimary),
          label: Text('Új lista', style: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w600)),
        ),
      ),
      const SizedBox(height: VelaSpace.s6),
      Expanded(
        child: switch (lists) {
          AsyncError(:final error) when !lists.hasValue => LoadError(error: error, onRetry: () => ref.invalidate(playlistsProvider)),
          AsyncValue(:final value?) => LayoutBuilder(builder: (context, box) {
              const gap = VelaSpace.s5;
              final n = math.max(2, ((box.maxWidth + gap) / (190 + gap)).floor());
              final w = (box.maxWidth - gap * (n - 1)) / n;
              final made = <Widget>[
                _ListCard(
                  cover: HeartTile(size: w, radius: 14),
                  title: 'Kedvenc dalok',
                  subtitle: favCount == null ? 'automatikus' : '$favCount szám · automatikus',
                  onOpen: () => nav.go(const PlaylistDest()),
                  onPlay: () => playFavorites(ref),
                  menu: () => MenuTarget(load: () => ref.read(favoriteTracksProvider.future), from: const PlayingFrom('Kedvenc dalok', 'lista')),
                ),
                for (final m in mixes) MixCard(mix: m),
              ];
              final own = <Widget>[
                for (final p in sorted(value))
                  _ListCard(
                    cover: CoverMosaic(covers: p.covers, size: w, radius: 14),
                    title: p.name,
                    subtitle: playlistLine(p.trackCount, p.durationMs),
                    onOpen: () => nav.go(PlaylistDest(p.id)),
                    onPlay: p.trackCount == 0 ? null : () => playPlaylist(ref, p),
                    menu: () => MenuTarget(
                      load: () async => [for (final i in (await ref.read(playlistDetailProvider(p.id).future)).items) i.track],
                      from: PlayingFrom(p.name, 'lista'),
                    ),
                  ),
                _NewTile(size: w, onTap: create),
              ];
              Widget grid(List<Widget> cards) =>
                  Wrap(spacing: gap, runSpacing: VelaSpace.s6, children: [for (final card in cards) SizedBox(width: w, child: card)]);
              return SingleChildScrollView(
                padding: const EdgeInsets.only(bottom: VelaSpace.s8),
                child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                  heading('Neked készült'),
                  grid(made),
                  const SizedBox(height: VelaSpace.s8),
                  heading(
                    'Saját listák',
                    trailing: PopupMenuButton<PlaylistSort>(
                      tooltip: 'Rendezés',
                      initialValue: sort,
                      color: c.backgroundPopover,
                      onSelected: (s) => ref.read(playlistSortProvider.notifier).set(s),
                      itemBuilder: (_) => [for (final s in PlaylistSort.values) PopupMenuItem(value: s, child: Text(s.label))],
                      child: Row(mainAxisSize: MainAxisSize.min, children: [
                        Text(sort.label, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
                        const SizedBox(width: VelaSpace.s1),
                        VelaSvgIcon(VelaIcons.chevronDown, size: 14, color: c.textSecondary),
                      ]),
                    ),
                  ),
                  if (value.isEmpty)
                    Padding(
                      padding: const EdgeInsets.only(bottom: VelaSpace.s4),
                      child: Text(
                        'Még nincs saját listád. Készíts egyet, vagy jobb kattintással adj hozzá számot egy új listához.',
                        style: VelaTypography.body.copyWith(color: c.textSecondary),
                      ),
                    ),
                  grid(own),
                ]),
              );
            }),
          _ => const Center(child: SizedBox.square(dimension: 24, child: CircularProgressIndicator(strokeWidth: 2))),
        },
      ),
    ]);
  }
}

class _ListCard extends StatefulWidget {
  const _ListCard({required this.cover, required this.title, required this.subtitle, required this.onOpen, this.onPlay, required this.menu});
  final Widget cover;
  final String title;
  final String subtitle;
  final VoidCallback onOpen;
  final VoidCallback? onPlay;
  final MenuTarget Function() menu;

  @override
  State<_ListCard> createState() => _ListCardState();
}

class _ListCardState extends State<_ListCard> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return ContextMenuArea(
      target: widget.menu,
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        onEnter: (_) => setState(() => _hover = true),
        onExit: (_) => setState(() => _hover = false),
        child: Semantics(
          button: true,
          label: '${widget.title}, ${widget.subtitle}',
          child: GestureDetector(
            onTap: widget.onOpen,
            onDoubleTap: widget.onPlay,
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              AnimatedSlide(
                duration: VelaMotion.base,
                curve: VelaMotion.standard,
                offset: Offset(0, _hover ? -0.02 : 0),
                child: Stack(children: [
                  DecoratedBox(
                    decoration: const BoxDecoration(boxShadow: [BoxShadow(color: Color(0x99000000), blurRadius: 44, offset: Offset(0, 22), spreadRadius: -14)]),
                    child: widget.cover,
                  ),
                  if (widget.onPlay != null)
                    Positioned(
                      right: 10,
                      bottom: 10,
                      child: AnimatedOpacity(
                        duration: VelaMotion.fast,
                        opacity: _hover ? 1 : 0,
                        child: VelaPlayButton(playing: false, size: 42, onPressed: _hover ? widget.onPlay : null),
                      ),
                    ),
                ]),
              ),
              const SizedBox(height: VelaSpace.s3),
              Text(widget.title, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
              Text(widget.subtitle, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.meta.copyWith(color: c.textSecondary)),
            ]),
          ),
        ),
      ),
    );
  }
}

class _NewTile extends StatefulWidget {
  const _NewTile({required this.size, required this.onTap});
  final double size;
  final VoidCallback onTap;

  @override
  State<_NewTile> createState() => _NewTileState();
}

class _NewTileState extends State<_NewTile> {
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
        label: 'Új lista',
        child: GestureDetector(
          onTap: widget.onTap,
          child: CustomPaint(
            painter: _DashedBorder(color: _hover ? const Color(0x47FFFFFF) : const Color(0x2EFFFFFF)),
            child: SizedBox.square(
              dimension: widget.size,
              child: Column(mainAxisAlignment: MainAxisAlignment.center, children: [
                VelaSvgIcon(VelaIcons.plus, size: 26, color: c.textSecondary),
                const SizedBox(height: VelaSpace.s2),
                Text('Új lista', style: VelaTypography.body.copyWith(color: c.textSecondary)),
              ]),
            ),
          ),
        ),
      ),
    );
  }
}

class _DashedBorder extends CustomPainter {
  _DashedBorder({required this.color});
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.5;
    final path = Path()..addRRect(RRect.fromRectAndRadius(Offset.zero & size, const Radius.circular(14)).deflate(0.75));
    for (final m in path.computeMetrics()) {
      for (var d = 0.0; d < m.length; d += 10) {
        canvas.drawPath(m.extractPath(d, math.min(d + 5, m.length)), paint);
      }
    }
  }

  @override
  bool shouldRepaint(_DashedBorder old) => old.color != color;
}

/// Egy lista oldala, vagy [PlaylistDest.favorites] esetén a „Kedvenc dalok”.
class PlaylistPage extends ConsumerWidget {
  const PlaylistPage({super.key, required this.dest});
  final PlaylistDest dest;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    if (dest.favorites) return const _Favorites();
    final id = dest.id!;
    final detail = ref.watch(playlistDetailProvider(id));
    return switch (detail) {
      AsyncValue(:final value?) => _Playlist(detail: value),
      AsyncError(:final error) => LoadError(error: error, onRetry: () => ref.invalidate(playlistDetailProvider(id))),
      _ => const Center(child: SizedBox.square(dimension: 24, child: CircularProgressIndicator(strokeWidth: 2))),
    };
  }
}

/// A lista fejléce: borító, felirat, név, összesítő, gombok.
class _Header extends StatelessWidget {
  const _Header({required this.cover, required this.title, required this.meta, required this.actions});
  final Widget Function(double size) cover;
  final String title;
  final String meta;
  final List<Widget> actions;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return LayoutBuilder(builder: (context, box) {
      final wide = box.maxWidth >= 900;
      final size = wide ? 230.0 : 160.0;
      return Row(crossAxisAlignment: CrossAxisAlignment.end, children: [
        cover(size),
        const SizedBox(width: 34),
        Expanded(
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text('LEJÁTSZÁSI LISTA', style: VelaTypography.labelCaps.copyWith(color: const Color(0xFFD4D4D8))),
            const SizedBox(height: VelaSpace.s2),
            Text(title, maxLines: 2, overflow: TextOverflow.ellipsis, style: VelaTypography.hero.copyWith(color: c.textPrimary, fontSize: wide ? 62 : 42)),
            const SizedBox(height: VelaSpace.s2),
            Text(meta, style: VelaTypography.bodyLg.copyWith(color: const Color(0xFFD4D4D8))),
            const SizedBox(height: VelaSpace.s5),
            Row(children: [for (final (i, a) in actions.indexed) ...[if (i > 0) const SizedBox(width: 14), a]]),
          ]),
        ),
      ]);
    });
  }
}

class _Playlist extends ConsumerStatefulWidget {
  const _Playlist({required this.detail});
  final PlaylistDetail detail;

  @override
  ConsumerState<_Playlist> createState() => _PlaylistState();
}

class _PlaylistState extends ConsumerState<_Playlist> {
  late List<PlaylistItem> _items = [...widget.detail.items];

  PlaylistSummary get _p => widget.detail.playlist;

  @override
  void didUpdateWidget(_Playlist old) {
    super.didUpdateWidget(old);
    if (!identical(old.detail, widget.detail)) _items = [...widget.detail.items];
  }

  List<Track> get _tracks => [for (final i in _items) i.track];

  void _play({int start = 0, bool shuffle = false}) =>
      ref.read(playerProvider.notifier).playTracks(_tracks, start: start, from: PlayingFrom(_p.name, 'lista'), shuffle: shuffle);

  Future<void> _move(int from, int to) async {
    final item = _items[from];
    setState(() {
      _items.removeAt(from);
      _items.insert(to, item);
    });
    try {
      await ref.read(playlistActionsProvider).move(_p.id, item.itemId, to);
    } catch (e) {
      _failed(e);
    }
  }

  Future<void> _remove(int index) async {
    final item = _items[index];
    setState(() => _items.removeAt(index));
    final actions = ref.read(playlistActionsProvider);
    try {
      await actions.remove(_p.id, item.itemId);
      ref.read(toastProvider.notifier).show(
        'Eltávolítva a listáról',
        detail: item.track.title,
        action: () async {
          try {
            await actions.add(_p.id, [item.track.id], position: index);
          } catch (e) {
            _failed(e);
          }
        },
      );
    } catch (e) {
      _failed(e);
    }
  }

  void _failed(Object e) {
    ref.invalidate(playlistDetailProvider(_p.id));
    ref.read(toastProvider.notifier).show('A lista nem változott', detail: e is ApiException ? e.message : '$e', tone: ToastTone.error);
  }

  Future<void> _rename() async {
    await showPlaylistNameDialog(context, rename: _p);
  }

  Future<void> _delete() async {
    final ok = await confirmDialog(
      context,
      title: 'Törlöd a listát?',
      text: '„${_p.name}” végleg törlődik (${_items.length} szám). A számok a zenetárban maradnak.',
      action: 'Törlés',
    );
    if (!ok || !mounted) return;
    try {
      await ref.read(playlistActionsProvider).delete(_p.id);
      final nav = ref.read(navProvider.notifier);
      ref.read(navProvider).canBack ? nav.back() : nav.go(const PlaylistsDest());
      ref.read(toastProvider.notifier).show('Lista törölve', detail: _p.name);
    } catch (e) {
      ref.read(toastProvider.notifier).show('A lista nem törölhető', detail: e is ApiException ? e.message : '$e', tone: ToastTone.error);
    }
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final totalMs = _items.fold<int>(0, (s, i) => s + (i.track.durationMs ?? 0));
    final covers = _p.covers;
    final glow = covers.isEmpty ? null : ref.watch(serverCoverColorProvider(covers.first)).value;
    return ListView(padding: const EdgeInsets.only(bottom: VelaSpace.s8), children: [
      _Header(
        cover: (size) => DecoratedBox(
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(14),
            boxShadow: [BoxShadow(color: (glow ?? Colors.black).withValues(alpha: 0.6), blurRadius: 70, offset: const Offset(0, 30), spreadRadius: -16)],
          ),
          child: CoverMosaic(covers: covers, size: size, radius: 14),
        ),
        title: _p.name,
        meta: playlistLine(_items.length, totalMs),
        actions: [
          VelaPlayButton(playing: false, size: 56, onPressed: _items.isEmpty ? null : _play),
          VelaIconButton(icon: VelaIcons.shuffle, label: 'Keverve', size: 46, onPressed: _items.isEmpty ? null : () => _play(shuffle: true)),
          VelaIconButton(icon: VelaIcons.pen, label: 'Átnevezés', size: 46, onPressed: _rename),
          MenuAnchor(
            style: velaMenuStyle(context),
            menuChildren: [
              MenuItemButton(style: velaMenuItemStyle(context), leadingIcon: VelaSvgIcon(VelaIcons.pen, size: 16, color: c.textSecondary), onPressed: _rename, child: const Text('Átnevezés…')),
              MenuItemButton(
                style: velaMenuItemStyle(context),
                leadingIcon: VelaSvgIcon(VelaIcons.trash, size: 16, color: const Color(0xFFFCA5A5)),
                onPressed: _delete,
                child: const Text('Lista törlése…', style: TextStyle(color: Color(0xFFFCA5A5))),
              ),
            ],
            builder: (context, controller, _) => VelaIconButton(
              icon: VelaIcons.more,
              label: 'Továbbiak',
              size: 46,
              onPressed: () => controller.isOpen ? controller.close() : controller.open(),
            ),
          ),
        ],
      ),
      const SizedBox(height: VelaSpace.s8),
      if (_items.isEmpty)
        const EmptyNote(title: 'A lista üres', text: 'Számot jobb kattintással adhatsz hozzá („Hozzáadás listához”), vagy húzd az oldalsávban a lista nevére.')
      else
        GlassPanel(
          padding: const EdgeInsets.all(VelaSpace.s2),
          child: SortableTracks(
            tracks: _tracks,
            leading: 24,
            onPlay: (ordered, start) => ref.read(playerProvider.notifier).playTracks(ordered, start: start, from: PlayingFrom(_p.name, 'lista')),
            menu: (i, play) => MenuTarget.track(_items[i].track, play: play, remove: () => _remove(i), removeLabel: 'Eltávolítás a listáról'),
            unsorted: ReorderList(
            wholeRow: true,
            itemCount: _items.length,
            itemKey: (i) => ValueKey(_items[i].itemId),
            onMove: _move,
            itemBuilder: (context, i, handle) {
              final t = _items[i].track;
              return TrackRow(
                track: t,
                number: i + 1,
                leading: handle,
                onPlay: () => _play(start: i),
                menu: () => MenuTarget.track(t, play: () => _play(start: i), remove: () => _remove(i), removeLabel: 'Eltávolítás a listáról'),
              );
            },
          ),
          ),
        ),
      if (_items.length > 1) ...[
        const SizedBox(height: VelaSpace.s3),
        Text('Húzással rendezhető · jobb kattintás: eltávolítás', textAlign: TextAlign.center, style: VelaTypography.meta.copyWith(color: c.textMuted)),
      ],
    ]);
  }
}

class _Favorites extends ConsumerWidget {
  const _Favorites();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final tracks = ref.watch(favoriteTracksProvider);
    final ids = ref.watch(favoritesProvider).value?.tracks;
    final list = [for (final t in tracks.value ?? const <Track>[]) if (ids == null || ids.contains(t.id)) t];
    final totalMs = list.fold<int>(0, (s, t) => s + (t.durationMs ?? 0));
    void play({int start = 0, bool shuffle = false}) =>
        ref.read(playerProvider.notifier).playTracks(list, start: start, from: const PlayingFrom('Kedvenc dalok', 'lista'), shuffle: shuffle);
    return ListView(padding: const EdgeInsets.only(bottom: VelaSpace.s8), children: [
      _Header(
        cover: (size) => HeartTile(size: size, radius: 14),
        title: 'Kedvenc dalok',
        meta: '${playlistLine(list.length, totalMs)} · automatikus',
        actions: [
          VelaPlayButton(playing: false, size: 56, onPressed: list.isEmpty ? null : play),
          VelaIconButton(icon: VelaIcons.shuffle, label: 'Keverve', size: 46, onPressed: list.isEmpty ? null : () => play(shuffle: true)),
        ],
      ),
      const SizedBox(height: VelaSpace.s8),
      switch (tracks) {
        AsyncError(:final error) when !tracks.hasValue => LoadError(error: error, onRetry: () => ref.invalidate(favoriteTracksProvider)),
        AsyncValue(hasValue: true) when list.isEmpty =>
          const EmptyNote(title: 'Még nincs kedvenc dalod', text: 'A szívvel jelölt számok automatikusan ide kerülnek.'),
        AsyncValue(hasValue: true) => GlassPanel(
            padding: const EdgeInsets.all(VelaSpace.s2),
            child: SortableTracks(
              tracks: list,
              onPlay: (ordered, start) =>
                  ref.read(playerProvider.notifier).playTracks(ordered, start: start, from: const PlayingFrom('Kedvenc dalok', 'lista')),
            ),
          ),
        _ => const Padding(padding: EdgeInsets.all(VelaSpace.s8), child: Center(child: SizedBox.square(dimension: 24, child: CircularProgressIndicator(strokeWidth: 2)))),
      },
    ]);
  }
}
