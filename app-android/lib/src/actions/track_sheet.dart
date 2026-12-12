/// Műveletek hosszú nyomásra (alsó lap): következőként, sorhoz, listához, kedvenc, előadó,
/// fájlinformáció. Albumon, mappán és listán ugyanez, a helyzethez illő pontokkal.
library;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

import '../library/artist_page.dart';
import '../shell/nav.dart';
import '../widgets.dart';

/// Amire a műveletek vonatkoznak.
final class TrackTarget {
  const TrackTarget({
    required this.title,
    required this.subtitle,
    required this.load,
    this.cover,
    this.covers = const [],
    this.format,
    this.track,
    this.album,
    this.artist,
    this.from,
    this.remove,
    this.removeLabel = 'Eltávolítás',
    this.suggested = false,
  });

  factory TrackTarget.track(Track t, {PlayingFrom? from, VoidCallback? remove, String removeLabel = 'Eltávolítás', bool suggested = false}) => TrackTarget(
        title: t.title,
        subtitle: '${t.shownArtist} · ${t.albumTitle}',
        cover: t.cover,
        format: t,
        load: () async => [t],
        track: t,
        artist: t.artistId == null ? null : ArtistRef(t.artistId!, t.shownArtist),
        from: from,
        remove: remove,
        removeLabel: removeLabel,
        suggested: suggested,
      );

  factory TrackTarget.album(AlbumSummary a, WidgetRef ref) => TrackTarget.albumWith(a, ref.read(apiProvider));

  /// A célt a kliens birtokában építi (a számok a lap bezárása után töltődnek, ekkor a `ref` már
  /// nem használható).
  static TrackTarget withClient(WidgetRef ref, TrackTarget Function(VelaClient api) build) => build(ref.read(apiProvider));

  /// A számokat a lap bezárása után tölti be, ezért a klienst kapja (nem a `ref`-et).
  factory TrackTarget.albumWith(AlbumSummary a, VelaClient api) => TrackTarget(
        title: a.title,
        subtitle: [a.artist.name, if (a.year != null) '${a.year}'].join(' · '),
        cover: a.cover,
        format: a,
        load: () async => (await api.album(a.id)).tracks,
        album: a,
        artist: a.artist,
        from: PlayingFrom(a.title, 'album', albumId: a.id),
      );

  final String title;
  final String subtitle;
  final String? cover;

  /// Lista mozaikja (ha nincs egyetlen borító).
  final List<String> covers;
  final AudioFormat? format;
  final Future<List<Track>> Function() load;
  final Track? track;
  final AlbumSummary? album;
  final ArtistRef? artist;
  final PlayingFrom? from;
  final VoidCallback? remove;
  final String removeLabel;

  /// Az ajánló tette a sorba: a lapon „Ne javasold”.
  final bool suggested;
}

/// A műveletek alsó lapja.
Future<void> showTrackSheet(BuildContext context, WidgetRef ref, TrackTarget target) =>
    showVelaSheet<void>(context, builder: (_) => _TrackSheet(target: target));

class _TrackSheet extends ConsumerWidget {
  const _TrackSheet({required this.target});
  final TrackTarget target;

  Future<void> _run(BuildContext context, Future<void> Function(List<Track>) f) async {
    // A lap bezárul: a hibaüzenethez a tárolót használjuk, nem a lap `ref`-jét.
    final container = ProviderScope.containerOf(context, listen: false);
    Navigator.of(context).pop();
    try {
      final tracks = await target.load();
      if (tracks.isNotEmpty) await f(tracks);
    } catch (e) {
      showErrorIn(container, 'Nem sikerült', e);
    }
  }

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final t = target;
    final favs = ref.watch(favoritesProvider).value;
    final fav = t.track != null ? favs?.tracks.contains(t.track!.id) ?? false : t.album != null && (favs?.albums.contains(t.album!.id) ?? false);
    final player = ref.read(playerProvider.notifier);
    return SingleChildScrollView(
      child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Container(
          padding: const EdgeInsets.fromLTRB(pageMargin, 0, pageMargin, 14),
          margin: const EdgeInsets.only(bottom: 6),
          decoration: const BoxDecoration(border: Border(bottom: BorderSide(color: Color(0x14FFFFFF)))),
          child: Row(children: [
            if (t.covers.isNotEmpty) CoverMosaic(covers: t.covers, size: 48, radius: 8) else Cover(t.cover, size: 48, radius: 8),
            const SizedBox(width: 12),
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(t.title, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodyLg.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
                Text(t.subtitle, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
              ]),
            ),
            if (t.format != null) QualityTag(t.format!),
          ]),
        ),
        SheetItem(icon: VelaIcons.queue, label: 'Lejátszás következőként', onTap: () => _run(context, (x) async => player.playNext(x))),
        SheetItem(icon: VelaIcons.list, label: 'Hozzáadás a sorhoz', onTap: () => _run(context, (x) async => player.appendTracks(x))),
        if (t.track != null || t.album != null)
          SheetItem(
            icon: VelaIcons.radio,
            label: 'Rádió indítása',
            onTap: () {
              // A lap bezárul; a rádiót a tároló indítja (ha nem sikerül, a sziget szól).
              final container = ProviderScope.containerOf(context, listen: false);
              Navigator.of(context).pop();
              final p = container.read(playerProvider.notifier);
              if (t.track != null) {
                p.startRadio(trackId: t.track!.id, name: t.track!.title);
              } else {
                p.startRadio(albumId: t.album!.id, name: t.album!.title);
              }
            },
          ),
        SheetItem(
          icon: VelaIcons.plus,
          label: 'Hozzáadás listához',
          onTap: () {
            final root = Navigator.of(context, rootNavigator: true).context;
            Navigator.of(context).pop();
            showAddToListSheet(root, t);
          },
        ),
        if (t.track != null || t.album != null)
          SheetItem(
            icon: fav ? VelaIcons.heartFilled : VelaIcons.heart,
            color: fav ? c.brandPink : null,
            label: fav ? 'Eltávolítás a kedvencek közül' : 'Kedvencekhez',
            onTap: () {
              final container = ProviderScope.containerOf(context, listen: false);
              Navigator.of(context).pop();
              final favs = container.read(favoritesProvider.notifier);
              final f = t.track != null ? favs.toggleTrack(t.track!.id) : favs.toggleAlbum(t.album!.id);
              f.catchError((Object e) => showErrorIn(container, 'A kedvenc nem változott', e));
            },
          ),
        if (t.artist != null)
          SheetItem(
            icon: VelaIcons.user,
            label: 'Ugrás az előadóhoz',
            onTap: () {
              Navigator.of(context).pop();
              openPage(ref, ArtistPage(id: t.artist!.id, name: t.artist!.name));
            },
          ),
        if (t.suggested && t.track != null)
          SheetItem(
            icon: VelaIcons.eyeOff,
            label: 'Ne javasold',
            onTap: () {
              final container = ProviderScope.containerOf(context, listen: false);
              Navigator.of(context).pop();
              container.read(playerProvider.notifier).dontSuggest(t.track!);
            },
          ),
        if (t.track != null)
          SheetItem(
            icon: VelaIcons.info,
            label: 'Fájlinformáció',
            onTap: () {
              final root = Navigator.of(context, rootNavigator: true).context;
              Navigator.of(context).pop();
              showTrackInfoSheet(root, t.track!);
            },
          ),
        if (t.remove != null)
          SheetItem(
            icon: VelaIcons.trash,
            label: t.removeLabel,
            color: c.statusDanger,
            onTap: () {
              Navigator.of(context).pop();
              t.remove!();
            },
          ),
        const SizedBox(height: 8),
      ]),
    );
  }
}

/// „Hozzáadás listához”: a listák pipával (ami már tartalmazza, az be van pipálva), felül
/// „Új lista…”; a „Kész” a kijelöltekhez adja.
Future<void> showAddToListSheet(BuildContext context, TrackTarget target) =>
    showVelaSheet<void>(context, builder: (_) => _AddToList(target: target));

class _AddToList extends ConsumerStatefulWidget {
  const _AddToList({required this.target});
  final TrackTarget target;

  @override
  ConsumerState<_AddToList> createState() => _AddToListState();
}

class _AddToListState extends ConsumerState<_AddToList> {
  final _selected = <int>{};
  bool _busy = false;

  late final Future<List<PlaylistSummary>> _lists = widget.target.track == null
      ? ref.read(apiProvider).playlists()
      : ref.read(apiProvider).playlists(containsTrack: widget.target.track!.id);

  Future<void> _done(List<PlaylistSummary> lists) async {
    if (_selected.isEmpty) {
      Navigator.of(context).pop();
      return;
    }
    setState(() => _busy = true);
    final container = ProviderScope.containerOf(context, listen: false);
    try {
      final tracks = await widget.target.load();
      final chosen = [for (final p in lists) if (_selected.contains(p.id)) p];
      if (chosen.length == 1) {
        await addToPlaylistWithUndo(container, chosen.single, tracks);
      } else {
        final actions = container.read(playlistActionsProvider);
        for (final p in chosen) {
          await actions.add(p.id, [for (final t in tracks) t.id]);
        }
        container.read(toastProvider.notifier).show('Hozzáadva ${chosen.length} listához', detail: widget.target.title);
      }
      if (mounted) Navigator.of(context).pop();
    } catch (e) {
      if (mounted) setState(() => _busy = false);
      showErrorIn(container, 'Nem sikerült hozzáadni', e);
    }
  }

  Future<void> _newList() async {
    final nav = Navigator.of(context);
    final root = Navigator.of(context, rootNavigator: true).context;
    final container = ProviderScope.containerOf(context, listen: false);
    try {
      final tracks = await widget.target.load();
      nav.pop();
      if (!root.mounted) return;
      final list = await showPlaylistNameDialog(root, trackIds: [for (final t in tracks) t.id]);
      if (list != null) container.read(toastProvider.notifier).show('Lista létrehozva', detail: list.name);
    } catch (e) {
      showErrorIn(container, 'Nem sikerült', e);
    }
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return FutureBuilder<List<PlaylistSummary>>(
      future: _lists,
      builder: (context, snap) {
        final lists = snap.data ?? const <PlaylistSummary>[];
        return Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(pageMargin, 0, pageMargin, 8),
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text('Hozzáadás listához', style: VelaTypography.title.copyWith(fontSize: 19, color: c.textPrimary)),
              const SizedBox(height: 2),
              Text('${widget.target.title} · ${widget.target.subtitle.split(' · ').first}',
                  maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
            ]),
          ),
          Flexible(
            child: ListView(shrinkWrap: true, children: [
              _ListRow(
                leading: Container(
                  width: 48,
                  height: 48,
                  decoration: BoxDecoration(borderRadius: BorderRadius.circular(10), border: Border.all(color: const Color(0x38FFFFFF), width: 1.5)),
                  alignment: Alignment.center,
                  child: VelaSvgIcon(VelaIcons.plus, size: 20, color: c.textSecondary),
                ),
                title: 'Új lista…',
                onTap: _newList,
              ),
              if (snap.connectionState != ConnectionState.done) const Loading(),
              if (snap.hasError) Padding(padding: const EdgeInsets.all(pageMargin), child: Text('A listák nem tölthetők be.', style: TextStyle(color: c.textSecondary))),
              for (final p in lists)
                _ListRow(
                  leading: CoverMosaic(covers: p.covers, size: 48, radius: 10),
                  title: p.name,
                  subtitle: '${p.trackCount} szám${p.durationMs > 0 ? ' · ${longDuration(p.durationMs)}' : ''}',
                  checked: p.containsTrack == true || _selected.contains(p.id),
                  enabled: p.containsTrack != true,
                  onTap: p.containsTrack == true ? null : () => setState(() => _selected.contains(p.id) ? _selected.remove(p.id) : _selected.add(p.id)),
                ),
            ]),
          ),
          Padding(
            padding: const EdgeInsets.fromLTRB(pageMargin, 12, pageMargin, 10),
            child: PillButton(label: 'Kész', busy: _busy, onPressed: () => _done(lists)),
          ),
        ]);
      },
    );
  }
}

class _ListRow extends StatelessWidget {
  const _ListRow({required this.leading, required this.title, this.subtitle, this.checked, this.enabled = true, this.onTap});
  final Widget leading;
  final String title;
  final String? subtitle;
  final bool? checked;
  final bool enabled;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return InkWell(
      onTap: onTap,
      child: Opacity(
        opacity: enabled ? 1 : 0.55,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: pageMargin, vertical: 8),
          child: Row(children: [
            leading,
            const SizedBox(width: 14),
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(title, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodyLg.copyWith(fontWeight: FontWeight.w500, color: c.textPrimary)),
                if (subtitle != null) Text(subtitle!, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
              ]),
            ),
            if (checked != null)
              Container(
                width: 24,
                height: 24,
                decoration: BoxDecoration(
                  borderRadius: BorderRadius.circular(7),
                  color: checked! ? c.actionAccent : null,
                  border: checked! ? null : Border.all(color: c.textMuted, width: 1.5),
                ),
                alignment: Alignment.center,
                child: checked! ? const VelaSvgIcon(VelaIcons.check, size: 15, color: Color(0xFF0A0A0C), strokeWidth: 2.4) : null,
              ),
          ]),
        ),
      ),
    );
  }
}

/// Számok egy listára, a szigeten „Visszavonás”-sal (a visszavonás a lap bezárása után is működik,
/// ezért a tárolót kapja).
Future<void> addToPlaylistWithUndo(ProviderContainer container, PlaylistSummary p, List<Track> tracks) async {
  final actions = container.read(playlistActionsProvider);
  final toast = container.read(toastProvider.notifier);
  await actions.add(p.id, [for (final t in tracks) t.id]);
  toast.show(
    tracks.length == 1 ? 'Hozzáadva a listához' : '${tracks.length} szám a listán',
    detail: p.name,
    actionLabel: 'Visszavonás',
    action: () async {
      try {
        final detail = await container.read(apiProvider).playlist(p.id);
        for (final item in detail.items.reversed.take(tracks.length)) {
          await actions.remove(p.id, item.itemId);
        }
        container.invalidate(playlistDetailProvider(p.id));
      } catch (e) {
        toast.show('Nem sikerült visszavonni', detail: e is ApiException ? e.message : '$e', tone: ToastTone.error);
      }
    },
  );
}

/// Egy szám fájljának adatai alsó lapon.
Future<void> showTrackInfoSheet(BuildContext context, Track t) => showVelaSheet<void>(context, builder: (context) {
      final c = context.vela;
      final rows = <(String, String)>[
        ('Cím', t.title),
        ('Előadó', t.shownArtist),
        ('Album', t.albumTitle),
        if (t.year != null) ('Év', '${t.year}'),
        ('Formátum', '${t.codecLabel} · ${t.resolution}'),
        ('Csatornák', t.channels == 2 ? '2.0 (sztereó)' : '${t.channels}'),
        if (t.durationMs != null) ('Hossz', formatDurationMs(t.durationMs)),
        ('Méret', formatBytes(t.fileSize)),
        ('Fájl', t.fileName),
      ];
      return SingleChildScrollView(
        padding: const EdgeInsets.fromLTRB(pageMargin, 0, pageMargin, 20),
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Text('Fájlinformáció', style: VelaTypography.title.copyWith(fontSize: 19, color: c.textPrimary)),
          const SizedBox(height: 12),
          for (final (k, v) in rows)
            Padding(
              padding: const EdgeInsets.symmetric(vertical: 7),
              child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                SizedBox(width: 96, child: Text(k, style: VelaTypography.bodySm.copyWith(color: c.textSecondary))),
                Expanded(child: SelectableText(v, style: VelaTypography.mono.copyWith(color: c.textPrimary, fontSize: 13))),
              ]),
            ),
        ]),
      );
    });

/// „Új lejátszási lista” (vagy átnevezés, ha [rename] meg van adva). Foglalt névnél a mező
/// alatt az „elnémuló hullám”. A kész listát adja vissza.
Future<PlaylistSummary?> showPlaylistNameDialog(BuildContext context, {List<int> trackIds = const [], PlaylistSummary? rename}) =>
    showDialog<PlaylistSummary>(
      context: context,
      useRootNavigator: true,
      barrierColor: const Color(0x99000000),
      builder: (_) => _NameDialog(trackIds: trackIds, rename: rename),
    );

class _NameDialog extends ConsumerStatefulWidget {
  const _NameDialog({required this.trackIds, this.rename});
  final List<int> trackIds;
  final PlaylistSummary? rename;

  @override
  ConsumerState<_NameDialog> createState() => _NameDialogState();
}

class _NameDialogState extends ConsumerState<_NameDialog> {
  late final _name = TextEditingController(text: widget.rename?.name ?? '');
  String? _error;
  bool _busy = false;

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  Future<void> _save() async {
    final name = _name.text.trim();
    if (name.isEmpty) {
      setState(() => _error = 'Adj nevet a listának.');
      return;
    }
    final old = widget.rename;
    if (old != null && name == old.name) {
      Navigator.of(context).pop();
      return;
    }
    setState(() {
      _busy = true;
      _error = null;
    });
    final actions = ref.read(playlistActionsProvider);
    try {
      final PlaylistSummary result;
      if (old != null) {
        await actions.rename(old.id, name);
        result = PlaylistSummary(id: old.id, name: name, trackCount: old.trackCount, durationMs: old.durationMs, covers: old.covers);
      } else {
        result = await actions.create(name, trackIds: widget.trackIds);
      }
      if (mounted) Navigator.of(context).pop(result);
    } catch (e) {
      if (!mounted) return;
      setState(() {
        _busy = false;
        _error = isNameTaken(e) ? 'Ilyen nevű lista már van.' : (e is ApiException ? e.message : '$e');
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final rename = widget.rename != null;
    return Dialog(
      backgroundColor: const Color(0xFF17171C),
      insetPadding: const EdgeInsets.symmetric(horizontal: 20),
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(24)),
      child: Padding(
        padding: const EdgeInsets.fromLTRB(22, 22, 22, 16),
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Text(rename ? 'Lista átnevezése' : 'Új lejátszási lista', style: VelaTypography.title.copyWith(color: c.textPrimary)),
          const SizedBox(height: VelaSpace.s2),
          Text(rename ? 'Az új név azonnal látszik mindenhol.' : 'A lista csak a tiéd; később átnevezheted.',
              style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
          const SizedBox(height: VelaSpace.s5),
          VelaField(
            label: 'Név',
            controller: _name,
            autofocus: true,
            error: _error,
            onChanged: (_) {
              if (_error != null) setState(() => _error = null);
            },
            onSubmitted: (_) => _save(),
          ),
          const SizedBox(height: 18),
          Row(mainAxisAlignment: MainAxisAlignment.end, children: [
            TextButton(onPressed: () => Navigator.of(context).pop(), child: Text('Mégse', style: TextStyle(color: c.textSecondary))),
            const SizedBox(width: 6),
            FilledButton(
              onPressed: _busy ? null : _save,
              style: FilledButton.styleFrom(backgroundColor: c.actionPrimary, foregroundColor: c.actionOnPrimary, shape: const StadiumBorder()),
              child: Text(rename ? 'Mentés' : 'Létrehozás'),
            ),
          ]),
        ]),
      ),
    );
  }
}

/// Megerősítés (pl. lista törlése). `true`, ha jóváhagyták.
Future<bool> confirmDialog(BuildContext context, {required String title, required String text, required String action}) async {
  final ok = await showDialog<bool>(
    context: context,
    useRootNavigator: true,
    barrierColor: const Color(0x99000000),
    builder: (context) {
      final c = context.vela;
      return AlertDialog(
        backgroundColor: const Color(0xFF17171C),
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(24)),
        title: Text(title, style: VelaTypography.title.copyWith(color: c.textPrimary)),
        content: Text(text, style: VelaTypography.body.copyWith(color: c.textSecondary)),
        actions: [
          TextButton(onPressed: () => Navigator.of(context).pop(false), child: Text('Mégse', style: TextStyle(color: c.textSecondary))),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            style: FilledButton.styleFrom(backgroundColor: c.statusDanger, foregroundColor: Colors.white, shape: const StadiumBorder()),
            child: Text(action),
          ),
        ],
      );
    },
  );
  return ok ?? false;
}
