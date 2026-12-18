import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart' show formatBytes;
import 'package:vela_ui/vela_ui.dart';

import '../shell/nav.dart';
import 'discover_page.dart' show startRadio;
import 'playlist_widgets.dart';
import 'widgets.dart';

/// Hány jobbklikkes menü van nyitva: amíg van, a lebegő panelek (pl. a sor) nem zárulnak be a
/// menüben tett kattintástól.
final openContextMenus = ValueNotifier<int>(0);

/// Amire a jobb klikkes menü vonatkozik: egy szám, egy album, egy mappa vagy egy lista.
@immutable
final class MenuTarget {
  const MenuTarget({required this.load, this.track, this.album, this.artist, this.from, this.play, this.remove, this.removeLabel = 'Eltávolítás', this.suggested = false});

  /// Egy szám; a „Lejátszás” alapból innen indítja a [play]-t (pl. az album többi számával).
  factory MenuTarget.track(Track t, {VoidCallback? play, PlayingFrom? from, VoidCallback? remove, String removeLabel = 'Eltávolítás', bool suggested = false}) => MenuTarget(
        load: () async => [t],
        track: t,
        artist: t.artistId == null ? null : ArtistRef(t.artistId!, t.shownArtist),
        from: from,
        play: play,
        remove: remove,
        removeLabel: removeLabel,
        suggested: suggested,
      );

  /// A számok (albumnál, mappánál, listánál betöltéssel).
  final Future<List<Track>> Function() load;
  final Track? track;
  final AlbumSummary? album;
  final ArtistRef? artist;
  final PlayingFrom? from;
  final VoidCallback? play;
  final VoidCallback? remove;
  final String removeLabel;

  /// Az ajánló tette a sorba: a menüben „Ne javasold”.
  final bool suggested;
}

/// A menük közös kinézete (sötét üveg, 14 px-es sarok).
MenuStyle velaMenuStyle(BuildContext context) => MenuStyle(
      backgroundColor: const WidgetStatePropertyAll(Color(0xF218181E)),
      surfaceTintColor: const WidgetStatePropertyAll(Colors.transparent),
      shape: const WidgetStatePropertyAll(RoundedRectangleBorder(borderRadius: BorderRadius.all(Radius.circular(14)), side: BorderSide(color: Color(0x1AFFFFFF)))),
      padding: const WidgetStatePropertyAll(EdgeInsets.all(6)),
      minimumSize: const WidgetStatePropertyAll(Size(250, 0)),
      elevation: const WidgetStatePropertyAll(16),
      shadowColor: const WidgetStatePropertyAll(Color(0x99000000)),
    );

ButtonStyle velaMenuItemStyle(BuildContext context) => ButtonStyle(
      minimumSize: const WidgetStatePropertyAll(Size(0, 36)),
      tapTargetSize: MaterialTapTargetSize.shrinkWrap,
      visualDensity: VisualDensity.compact,
      padding: const WidgetStatePropertyAll(EdgeInsets.symmetric(horizontal: 10)),
      shape: const WidgetStatePropertyAll(RoundedRectangleBorder(borderRadius: BorderRadius.all(Radius.circular(8)))),
      foregroundColor: const WidgetStatePropertyAll(Color(0xFFE4E4E7)),
      iconColor: WidgetStatePropertyAll(context.vela.textSecondary),
      textStyle: WidgetStatePropertyAll(VelaTypography.bodySm.copyWith(fontSize: 13.5)),
      overlayColor: const WidgetStatePropertyAll(Color(0x14FFFFFF)),
    );

/// Jobb kattintásra (vagy a ⋯ gombbal) a szám-, album-, mappa- és listamenü.
class ContextMenuArea extends ConsumerStatefulWidget {
  const ContextMenuArea({super.key, required this.target, required this.child});

  /// Csak megnyitáskor hívódik (a sorok olcsók maradnak).
  final MenuTarget Function() target;
  final Widget child;

  @override
  ConsumerState<ContextMenuArea> createState() => ContextMenuAreaState();
}

class ContextMenuAreaState extends ConsumerState<ContextMenuArea> {
  final _controller = MenuController();
  MenuTarget? _target;
  Offset? _position;

  /// Megnyitás a megadott helyen (a terület bal felső sarkától), vagy alatta.
  void open([Offset? position]) {
    setState(() {
      _target = widget.target();
      _position = position;
    });
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted && _target != null) _controller.open(position: _position);
    });
  }

  void _close() => _controller.close();

  // A menüpontok a bezárás után futnak, ezért mind a megnyitáskori célpontot kapják.

  Future<void> _run(MenuTarget target, Future<void> Function(List<Track> tracks) f) async {
    _close();
    try {
      final tracks = await target.load();
      if (tracks.isEmpty) return;
      await f(tracks);
    } catch (e) {
      ref.read(toastProvider.notifier).show('Nem sikerült', detail: e is ApiException ? e.message : '$e', tone: ToastTone.error);
    }
  }

  void _play(MenuTarget target) {
    if (target.play != null) {
      _close();
      target.play!();
      return;
    }
    _run(target, (t) async => ref.read(playerProvider.notifier).playTracks(t, from: target.from));
  }

  void _playNext(MenuTarget target) => _run(target, (t) async => ref.read(playerProvider.notifier).playNext(t));
  void _queue(MenuTarget target) => _run(target, (t) async => ref.read(playerProvider.notifier).appendTracks(t));

  void _toggleFavorite(MenuTarget target) {
    _close();
    final favs = ref.read(favoritesProvider.notifier);
    final f = target.track != null ? favs.toggleTrack(target.track!.id) : (target.album != null ? favs.toggleAlbum(target.album!.id) : null);
    f?.catchError((Object e) {
      ref.read(toastProvider.notifier).show('A kedvenc nem változott', detail: e is ApiException ? e.message : '$e', tone: ToastTone.error);
    });
  }

  void _info(MenuTarget target) {
    _close();
    showTrackInfo(context, target.track!);
  }

  void _artist(MenuTarget target) {
    _close();
    ref.read(nowPlayingOpenProvider.notifier).close();
    ref.read(navProvider.notifier).go(ArtistDest(target.artist!.id));
  }

  /// A szám egy másik albumverzióból (pl. 24/96 a CD helyett), az album többi számával.
  Future<void> _playVersion(Track t, AlbumSummary album, AlbumVersion v) async {
    _close();
    final detail = await ref.read(albumDetailProvider((album.id, v.id)).future);
    final i = matchingTrackIndex(detail.tracks, t);
    if (i == null) {
      ref.read(toastProvider.notifier).show('Ebben a verzióban nincs meg ez a szám', tone: ToastTone.error);
      return;
    }
    ref.read(playerProvider.notifier).playTracks(detail.tracks, start: i, from: PlayingFrom(album.title, 'album', albumId: album.id));
  }

  void _radio(MenuTarget target) {
    _close();
    ref.read(nowPlayingOpenProvider.notifier).close();
    final t = target.track;
    final a = target.album;
    final artist = target.artist;
    if (t != null) {
      unawaited(startRadio(ref, trackId: t.id, name: t.title));
    } else if (a != null) {
      unawaited(startRadio(ref, albumId: a.id, name: a.title));
    } else if (artist != null) {
      unawaited(startRadio(ref, artistId: artist.id, name: artist.name));
    }
  }

  void _dontSuggest(MenuTarget target) {
    _close();
    unawaited(ref.read(playerProvider.notifier).dontSuggest(target.track!));
  }

  void _remove(MenuTarget target) {
    _close();
    target.remove!();
  }

  void _newList(MenuTarget target) => _run(target, (tracks) async {
        if (!mounted) return;
        final list = await showPlaylistNameDialog(context, trackIds: [for (final t in tracks) t.id]);
        if (list != null) ref.read(toastProvider.notifier).show('Lista létrehozva', detail: list.name);
      });

  void _addTo(MenuTarget target, PlaylistSummary p) => _run(target, (tracks) => addToPlaylistWithUndo(ref, p, tracks));

  Map<ShortcutActivator, VoidCallback> _keys(MenuTarget t) => {
        const SingleActivator(LogicalKeyboardKey.keyQ): () => _queue(t),
        if (t.track != null || t.album != null) const SingleActivator(LogicalKeyboardKey.keyL): () => _toggleFavorite(t),
        if (t.track != null) const SingleActivator(LogicalKeyboardKey.keyI): () => _info(t),
        if (t.remove != null) const SingleActivator(LogicalKeyboardKey.delete): () => _remove(t),
      };

  List<Widget> _items(BuildContext context) {
    final target = _target;
    if (target == null) return const [];
    final c = context.vela;
    final style = velaMenuItemStyle(context);
    final favs = ref.watch(favoritesProvider).value;
    final fav = target.track != null
        ? favs?.tracks.contains(target.track!.id) ?? false
        : target.album != null && (favs?.albums.contains(target.album!.id) ?? false);
    final lists = ref.watch(playlistsProvider);
    Widget icon(VelaIcons i) => VelaSvgIcon(i, size: 16, color: c.textSecondary);
    Widget item(VelaIcons i, String label, VoidCallback onPressed, {SingleActivator? key}) =>
        MenuItemButton(style: style, leadingIcon: icon(i), shortcut: key, onPressed: onPressed, child: Text(label));
    const divider = Divider(height: 11, thickness: 1, indent: 4, endIndent: 4, color: Color(0x14FFFFFF));
    final poster = switch (target) {
      MenuTarget(track: final t?) => _Poster(cover: t.cover, title: t.title, subtitle: [t.shownArtist, if (t.albumTitle.isNotEmpty) t.albumTitle].join(' · ')),
      MenuTarget(album: final a?) => _Poster(cover: a.cover, title: a.title, subtitle: [a.artist.name, if (a.year != null) '${a.year}'].join(' · ')),
      _ => null,
    };
    return [
      ?poster,
      item(VelaIcons.play, 'Lejátszás', () => _play(target), key: const SingleActivator(LogicalKeyboardKey.enter)),
      item(VelaIcons.queue, 'Lejátszás következőként', () => _playNext(target)),
      item(VelaIcons.list, 'Hozzáadás a sorhoz', () => _queue(target), key: const SingleActivator(LogicalKeyboardKey.keyQ)),
      SubmenuButton(
        style: style,
        menuStyle: velaMenuStyle(context),
        leadingIcon: icon(VelaIcons.plus),
        menuChildren: [
          item(VelaIcons.plus, 'Új lista…', () => _newList(target)),
          divider,
          ...switch (lists) {
            AsyncValue(:final value?) => [
                for (final p in value)
                  MenuItemButton(
                    style: style,
                    leadingIcon: CoverMosaic(covers: p.covers, size: 22, radius: 4),
                    onPressed: () => _addTo(target, p),
                    child: ConstrainedBox(constraints: const BoxConstraints(maxWidth: 220), child: Text(p.name, overflow: TextOverflow.ellipsis)),
                  ),
              ],
            AsyncError() => [MenuItemButton(style: style, child: const Text('A listák nem tölthetők be'))],
            _ => [MenuItemButton(style: style, child: const Text('Betöltés…'))],
          },
        ],
        child: const Text('Hozzáadás listához'),
      ),
      if (target.track != null || target.album != null || target.artist != null) divider,
      if (target.track != null || target.album != null)
        item(fav ? VelaIcons.heartFilled : VelaIcons.heart, fav ? 'Eltávolítás a kedvencek közül' : 'Kedvencekhez', () => _toggleFavorite(target),
            key: const SingleActivator(LogicalKeyboardKey.keyL)),
      if (target.artist != null) item(VelaIcons.user, 'Ugrás az előadóhoz', () => _artist(target)),
      if (target.track != null || target.album != null) item(VelaIcons.radio, 'Rádió indítása', () => _radio(target)),
      if (target.suggested && target.track != null) item(VelaIcons.eyeOff, 'Ne javasold', () => _dontSuggest(target)),
      if (target.track case final t?)
        if (ref.watch(albumDetailProvider((t.albumId, null))).value case final d? when d.versions.length > 1)
          SubmenuButton(
            style: style,
            menuStyle: velaMenuStyle(context),
            leadingIcon: icon(VelaIcons.disc),
            menuChildren: [
              for (final v in d.versions)
                MenuItemButton(
                  style: style,
                  leadingIcon: SizedBox(width: 16, child: v.id == t.versionId ? VelaSvgIcon(VelaIcons.check, size: 14, color: c.actionAccent) : null),
                  onPressed: () => _playVersion(t, d.album, v),
                  child: Text(versionLabel(v, long: true)),
                ),
            ],
            child: const Text('Lejátszás másik verzióban'),
          ),
      if (target.track != null) ...[
        divider,
        item(VelaIcons.info, 'Fájlinformáció', () => _info(target), key: const SingleActivator(LogicalKeyboardKey.keyI)),
      ],
      if (target.remove != null) ...[
        divider,
        item(VelaIcons.trash, target.removeLabel, () => _remove(target), key: const SingleActivator(LogicalKeyboardKey.delete)),
      ],
    ];
  }

  @override
  Widget build(BuildContext context) {
    final t = _target;
    final withPoster = t != null && (t.track != null || t.album != null);
    return CallbackShortcuts(
      bindings: t == null ? const {} : _keys(t),
      child: MenuAnchor(
        controller: _controller,
        // Poszteres menü: rögzített szélesség, a borító pontosan kitölti (A · cím a borítón).
        style: withPoster
            ? velaMenuStyle(context).copyWith(
                minimumSize: const WidgetStatePropertyAll(Size(_menuWidth, 0)),
                maximumSize: const WidgetStatePropertyAll(Size(_menuWidth, double.infinity)),
              )
            : velaMenuStyle(context),
        consumeOutsideTap: true,
        onOpen: () => openContextMenus.value++,
        onClose: () {
          openContextMenus.value = (openContextMenus.value - 1).clamp(0, 1 << 20);
          if (mounted) setState(() => _target = null);
        },
        menuChildren: _items(context),
        child: GestureDetector(
          behavior: HitTestBehavior.translucent,
          onSecondaryTapUp: (d) => open(d.localPosition),
          child: widget.child,
        ),
      ),
    );
  }
}

const _menuWidth = 300.0;

/// A menü tetején a borító a menü szélességében, alján a cím és az előadó.
class _Poster extends ConsumerWidget {
  const _Poster({required this.cover, required this.title, required this.subtitle});
  final String? cover;
  final String title;
  final String subtitle;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    const size = _menuWidth - 12;
    return Padding(
      padding: const EdgeInsets.only(bottom: 6),
      child: ClipRRect(
        borderRadius: BorderRadius.circular(10),
        child: SizedBox.square(
          dimension: size,
          child: Stack(fit: StackFit.expand, children: [
            CoverBox(image: ref.watch(coverImageProvider((cover, 512))), size: size, radius: 0),
            const DecoratedBox(
              decoration: BoxDecoration(
                gradient: LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color(0x00000000), Color(0xD9000000)], stops: [0.55, 1]),
              ),
            ),
            Positioned(
              left: 12,
              right: 12,
              bottom: 10,
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
                Text(title, maxLines: 2, overflow: TextOverflow.ellipsis, style: VelaTypography.body.copyWith(fontSize: 15, fontWeight: FontWeight.w700, color: Colors.white)),
                if (subtitle.isNotEmpty)
                  Text(subtitle, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodySm.copyWith(fontSize: 12, color: const Color(0xFFD4D4D8))),
              ]),
            ),
          ]),
        ),
      ),
    );
  }
}

/// Számok egy listára, a szigeten „Visszavonás”-sal (az utolsó ennyi elemet veszi le).
Future<void> addToPlaylistWithUndo(WidgetRef ref, PlaylistSummary p, List<Track> tracks) async {
  final actions = ref.read(playlistActionsProvider);
  final toast = ref.read(toastProvider.notifier);
  await actions.add(p.id, [for (final t in tracks) t.id]);
  toast.show(
    tracks.length == 1 ? 'Hozzáadva a listához' : '${tracks.length} szám a listán',
    detail: p.name,
    action: () async {
      try {
        final detail = await ref.read(apiProvider).playlist(p.id);
        final added = detail.items.reversed.take(tracks.length);
        for (final item in added) {
          await actions.remove(p.id, item.itemId);
        }
        ref.invalidate(playlistDetailProvider(p.id));
      } catch (e) {
        toast.show('Nem sikerült visszavonni', detail: e is ApiException ? e.message : '$e', tone: ToastTone.error);
      }
    },
  );
}

/// Egy szám fájljának adatai párbeszédablakban.
Future<void> showTrackInfo(BuildContext context, Track t) => showGlassDialog<void>(
      context,
      Builder(builder: (context) {
        final c = context.vela;
        final rows = <(String, String)>[
          ('Cím', t.title),
          ('Előadó', t.shownArtist),
          ('Album', t.albumTitle),
          if (t.year != null) ('Év', '${t.year}'),
          ('Formátum', trackFileLine(t)),
          ('Csatornák', t.channels == 2 ? '2.0 (sztereó)' : '${t.channels}'),
          if (t.durationMs != null) ('Hossz', formatDurationMs(t.durationMs)),
          ('Méret', formatBytes(t.fileSize)),
          ('Fájl', t.fileName),
        ];
        return Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Text('Fájlinformáció', style: VelaTypography.title.copyWith(color: c.textPrimary, fontSize: 22)),
          const SizedBox(height: VelaSpace.s4),
          for (final (k, v) in rows)
            Padding(
              padding: const EdgeInsets.symmetric(vertical: 6),
              child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                SizedBox(width: 96, child: Text(k, style: VelaTypography.bodySm.copyWith(color: c.textSecondary))),
                Expanded(child: SelectableText(v, style: VelaTypography.mono.copyWith(color: c.textPrimary, fontSize: 13))),
              ]),
            ),
          const SizedBox(height: VelaSpace.s4),
          Align(alignment: Alignment.centerRight, child: DialogButton(label: 'Bezárás', onPressed: () => Navigator.of(context).pop())),
        ]);
      }),
    );
