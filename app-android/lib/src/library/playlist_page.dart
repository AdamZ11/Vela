/// Lejátszási lista és a Kedvenc dalok oldala: mozaik, „LEJÁTSZÁSI LISTA”, név, átnevezés,
/// törlés, a számok (eltávolítás visszavonással).
library;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../actions/track_sheet.dart';
import '../widgets.dart';

class PlaylistPage extends ConsumerWidget {
  const PlaylistPage({super.key, required this.id});
  final int id;

  Future<void> _delete(BuildContext context, WidgetRef ref, PlaylistSummary p) async {
    final container = ProviderScope.containerOf(context, listen: false);
    final ok = await confirmDialog(context, title: 'Lista törlése', text: 'A „${p.name}” lista törlődik. A számok a zenetárban maradnak.', action: 'Törlés');
    if (!ok) return;
    try {
      await container.read(playlistActionsProvider).delete(p.id);
      if (context.mounted) Navigator.of(context).maybePop();
      container.read(toastProvider.notifier).show('Lista törölve', detail: p.name);
    } catch (e) {
      showErrorIn(container, 'Nem sikerült törölni', e);
    }
  }

  Future<void> _remove(ProviderContainer container, PlaylistSummary p, PlaylistItem item, int position) async {
    final actions = container.read(playlistActionsProvider);
    try {
      await actions.remove(p.id, item.itemId);
      container.read(toastProvider.notifier).show(
            'Eltávolítva a listáról',
            detail: item.track.title,
            actionLabel: 'Visszavonás',
            action: () => actions.add(p.id, [item.track.id], position: position).catchError((Object e) => showErrorIn(container, 'Nem sikerült visszavonni', e)),
          );
    } catch (e) {
      showErrorIn(container, 'Nem sikerült eltávolítani', e);
    }
  }

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final async = ref.watch(playlistDetailProvider(id));
    return _ListScaffold(
      async: async.whenData((d) => d),
      onRetry: () => ref.invalidate(playlistDetailProvider(id)),
      builder: (d) {
        final p = d.playlist;
        final tracks = [for (final i in d.items) i.track];
        final from = PlayingFrom(p.name, 'lista');
        return _ListBody(
          art: CoverMosaic(covers: p.covers, size: 210, radius: 16),
          name: p.name,
          meta: '${p.trackCount} szám${p.durationMs > 0 ? ' · ${longDuration(p.durationMs)}' : ''}',
          actions: [
            TopIcon(VelaIcons.pen, tooltip: 'Átnevezés', onPressed: () => showPlaylistNameDialog(context, rename: p)),
            TopIcon(VelaIcons.trash, tooltip: 'Lista törlése', onPressed: () => _delete(context, ref, p)),
          ],
          tracks: tracks,
          from: from,
          onRemove: (i) => _remove(ProviderScope.containerOf(context, listen: false), p, d.items[i], i),
          removeLabel: 'Eltávolítás a listáról',
          empty: 'A lista még üres. Számot a „⋯” menü „Hozzáadás listához” pontjával tehetsz rá.',
        );
      },
    );
  }
}

class FavoritesPage extends ConsumerWidget {
  const FavoritesPage({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    ref.listen(favoritesProvider, (prev, next) {
      if (prev?.value?.tracks.length != next.value?.tracks.length) ref.invalidate(favoriteTracksProvider);
    });
    final async = ref.watch(favoriteTracksProvider);
    return _ListScaffold(
      async: async,
      onRetry: () => ref.invalidate(favoriteTracksProvider),
      builder: (tracks) => _ListBody(
        art: const HeartTile(size: 210, radius: 16),
        name: 'Kedvenc dalok',
        meta: '${tracks.length} szám${tracks.isEmpty ? '' : ' · ${longDuration(tracks.fold(0, (s, t) => s + (t.durationMs ?? 0)))}'}',
        tracks: tracks,
        from: const PlayingFrom('Kedvenc dalok', 'lista'),
        empty: 'Még nincs kedvenc dalod. A „⋯” menüben vagy a Most szól oldalon a szívvel jelölhetsz.',
      ),
    );
  }
}

class _ListScaffold<T> extends StatelessWidget {
  const _ListScaffold({required this.async, required this.onRetry, required this.builder});
  final AsyncValue<T> async;
  final VoidCallback onRetry;
  final Widget Function(T) builder;

  @override
  Widget build(BuildContext context) => Scaffold(
        backgroundColor: Colors.transparent,
        body: PageGlow(
          color: const Color(0xFF8E4FA8),
          child: SafeArea(
            bottom: false,
            child: switch (async) {
              AsyncData(:final value) => builder(value),
              AsyncError(:final error) => Column(children: [const BackRow(), Expanded(child: LoadError(error: error, onRetry: onRetry))]),
              _ => const Column(children: [BackRow(), Expanded(child: Loading())]),
            },
          ),
        ),
      );
}

class _ListBody extends ConsumerWidget {
  const _ListBody({
    required this.art,
    required this.name,
    required this.meta,
    required this.tracks,
    required this.from,
    required this.empty,
    this.actions = const [],
    this.onRemove,
    this.removeLabel = 'Eltávolítás',
  });

  final Widget art;
  final String name;
  final String meta;
  final List<Track> tracks;
  final PlayingFrom from;
  final String empty;
  final List<Widget> actions;
  final void Function(int)? onRemove;
  final String removeLabel;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final player = ref.read(playerProvider.notifier);
    return CustomScrollView(slivers: [
      SliverToBoxAdapter(child: BackRow(actions: actions)),
      SliverToBoxAdapter(
        child: Column(children: [
          const SizedBox(height: 6),
          art,
          const SizedBox(height: 20),
          Text('LEJÁTSZÁSI LISTA', style: VelaTypography.labelCaps.copyWith(color: c.textMuted)),
          const SizedBox(height: 6),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: pageMargin),
            child: Text(name, textAlign: TextAlign.center, style: VelaTypography.h2.copyWith(fontSize: 26, color: c.textPrimary)),
          ),
          const SizedBox(height: 6),
          Text(meta, style: VelaTypography.bodyLg.copyWith(color: c.textSecondary)),
          PlayShuffleButtons(
            onPlay: tracks.isEmpty ? null : () => player.playTracks(tracks, from: from),
            onShuffle: tracks.isEmpty ? null : () => player.playTracks(tracks, from: from, shuffle: true),
          ),
          const SizedBox(height: 10),
        ]),
      ),
      if (tracks.isEmpty)
        SliverToBoxAdapter(
          child: Padding(
            padding: const EdgeInsets.fromLTRB(pageMargin + 8, 24, pageMargin + 8, 0),
            child: Text(empty, textAlign: TextAlign.center, style: VelaTypography.body.copyWith(color: c.textSecondary)),
          ),
        ),
      SliverList.builder(
        itemCount: tracks.length,
        itemBuilder: (_, i) => TrackTile(
          track: tracks[i],
          from: from,
          onPlay: () => player.playTracks(tracks, start: i, from: from),
          onRemove: onRemove == null ? null : () => onRemove!(i),
          removeLabel: removeLabel,
        ),
      ),
      const SliverToBoxAdapter(child: BottomGap()),
    ]);
  }
}
