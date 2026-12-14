import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../library/playlist_widgets.dart';
import '../library/track_menu.dart' show addToPlaylistWithUndo;
import 'nav.dart';

/// Az oldalsáv (N1): jel, oldalak, a szerver állapota, Beállítások.
class Sidebar extends ConsumerWidget {
  const Sidebar({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final current = ref.watch(navProvider.select((n) => n.current));
    final nav = ref.read(navProvider.notifier);
    final np = ref.read(nowPlayingOpenProvider.notifier);
    void go(Dest d) {
      np.close();
      nav.go(d);
    }

    return SizedBox(
      width: VelaLayout.sidebar,
      child: GlassPanel(
        radius: 20,
        padding: const EdgeInsets.fromLTRB(VelaSpace.s3, 22, VelaSpace.s3, VelaSpace.s3),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            const Padding(padding: EdgeInsets.only(left: VelaSpace.s3), child: Align(alignment: Alignment.centerLeft, child: VelaLogo(height: 26))),
            const SizedBox(height: VelaSpace.s6),
            _Item(icon: VelaIcons.home, label: 'Kezdőlap', selected: current is HomeDest, onTap: () => go(const HomeDest())),
            _Item(icon: VelaIcons.sparkle, label: 'Felfedezés', selected: current is DiscoverDest, onTap: () => go(const DiscoverDest())),
            _Item(icon: VelaIcons.search, label: 'Keresés', selected: current is SearchDest, onTap: () => go(const SearchDest())),
            _Header('Zenetár', color: c.textMuted),
            _Item(
              icon: VelaIcons.disc,
              label: 'Albumok',
              selected: current is AlbumsDest || current is AlbumDest,
              onTap: () => go(const AlbumsDest()),
            ),
            _Item(
              icon: VelaIcons.artist,
              label: 'Előadók',
              selected: current is ArtistsDest || current is ArtistDest,
              onTap: () => go(const ArtistsDest()),
            ),
            _Item(icon: VelaIcons.note, label: 'Dalok', selected: current is TracksDest, onTap: () => go(const TracksDest())),
            _Item(icon: VelaIcons.folder, label: 'Mappák', selected: current is FoldersDest, onTap: () => go(const FoldersDest())),
            _Item(
              icon: VelaIcons.monitor,
              label: 'Videók',
              selected: current is VideosDest || current is VideoDest,
              onTap: () => go(const VideosDest()),
            ),
            _Header('Lejátszási listák', color: c.textMuted, onTap: () => go(const PlaylistsDest()), selected: current is PlaylistsDest),
            Expanded(child: _Lists(current: current, go: go)),
            const _ServerCard(),
            const SizedBox(height: VelaSpace.s2),
            _Item(icon: VelaIcons.settings, label: 'Beállítások', selected: current is SettingsDest, onTap: () => go(const SettingsDest())),
          ],
        ),
      ),
    );
  }
}

class _Header extends StatelessWidget {
  const _Header(this.text, {required this.color, this.onTap, this.selected = false});
  final String text;
  final Color color;
  final VoidCallback? onTap;
  final bool selected;

  @override
  Widget build(BuildContext context) {
    final label = Text(text.toUpperCase(), style: VelaTypography.labelCaps.copyWith(color: selected ? context.vela.textPrimary : color));
    return Padding(
      padding: const EdgeInsets.fromLTRB(VelaSpace.s3, VelaSpace.s5, VelaSpace.s3, VelaSpace.s2),
      child: onTap == null
          ? label
          : Align(
              alignment: Alignment.centerLeft,
              child: Semantics(
                button: true,
                child: MouseRegion(cursor: SystemMouseCursors.click, child: GestureDetector(onTap: onTap, child: label)),
              ),
            ),
    );
  }
}

/// A listák az oldalsávban: „Kedvenc dalok”, a saját listák, „Új lista”.
class _Lists extends ConsumerWidget {
  const _Lists({required this.current, required this.go});
  final Dest current;
  final void Function(Dest) go;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final lists = ref.watch(playlistsProvider).value ?? const [];
    return ListView(padding: EdgeInsets.zero, children: [
      // Számot ide húzva kedvencnek jelöli (ha már az, nem változik).
      DragTarget<Track>(
        onAcceptWithDetails: (d) {
          final ids = ref.read(favoritesProvider).value?.tracks;
          if (ids != null && ids.contains(d.data.id)) return;
          ref.read(favoritesProvider.notifier).toggleTrack(d.data.id).then((_) {
            ref.read(toastProvider.notifier).show('Hozzáadva a kedvencekhez', detail: d.data.title);
          }).catchError((Object e) {
            ref.read(toastProvider.notifier).show('A kedvenc nem változott', detail: e is ApiException ? e.message : '$e', tone: ToastTone.error);
          });
        },
        builder: (context, candidates, _) => DecoratedBox(
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(VelaRadius.control),
            border: Border.all(color: candidates.isEmpty ? const Color(0x00000000) : context.vela.actionAccent, width: 1.5),
          ),
          child: _Item(
            leading: const HeartTile(size: 22, radius: 5),
            label: 'Kedvenc dalok',
            selected: current == const PlaylistDest(),
            onTap: () => go(const PlaylistDest()),
          ),
        ),
      ),
      for (final p in lists)
        // Számot ide húzva a listához adja.
        DragTarget<Track>(
          onAcceptWithDetails: (d) => addToPlaylistWithUndo(ref, p, [d.data]).catchError((Object e) {
            ref.read(toastProvider.notifier).show('Nem sikerült hozzáadni', detail: e is ApiException ? e.message : '$e', tone: ToastTone.error);
          }),
          builder: (context, candidates, _) => DecoratedBox(
            decoration: BoxDecoration(
              borderRadius: BorderRadius.circular(VelaRadius.control),
              border: Border.all(color: candidates.isEmpty ? const Color(0x00000000) : context.vela.actionAccent, width: 1.5),
            ),
            child: _Item(
              leading: CoverMosaic(covers: p.covers, size: 22, radius: 4),
              label: p.name,
              selected: current == PlaylistDest(p.id),
              onTap: () => go(PlaylistDest(p.id)),
            ),
          ),
        ),
      _Item(
        icon: VelaIcons.plus,
        label: 'Új lista',
        selected: false,
        onTap: () async {
          final p = await showPlaylistNameDialog(context);
          if (p != null) go(PlaylistDest(p.id));
        },
      ),
    ]);
  }
}

class _Item extends StatefulWidget {
  const _Item({this.icon, this.leading, required this.label, required this.selected, required this.onTap});
  final VelaIcons? icon;
  final Widget? leading;
  final String label;
  final bool selected;
  final VoidCallback onTap;

  @override
  State<_Item> createState() => _ItemState();
}

class _ItemState extends State<_Item> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final fg = widget.selected ? c.textPrimary : c.textSecondary;
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: Semantics(
        button: true,
        selected: widget.selected,
        label: widget.label,
        child: GestureDetector(
          onTap: widget.onTap,
          child: AnimatedContainer(
            duration: VelaMotion.fast,
            height: 38,
            margin: const EdgeInsets.only(bottom: 2),
            padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s3),
            decoration: BoxDecoration(
              color: widget.selected ? const Color(0x1FFFFFFF) : (_hover ? const Color(0x0FFFFFFF) : Colors.transparent),
              borderRadius: BorderRadius.circular(VelaRadius.control),
            ),
            child: Row(children: [
              widget.leading ?? VelaSvgIcon(widget.icon!, size: 18, color: fg),
              const SizedBox(width: VelaSpace.s3),
              Expanded(
                child: Text(
                  widget.label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: VelaTypography.body.copyWith(color: fg, fontWeight: widget.selected ? FontWeight.w600 : FontWeight.w500),
                ),
              ),
            ]),
          ),
        ),
      ),
    );
  }
}

/// „Szerver online / Zenetár szinkronban”, vagy pirosan „Nincs kapcsolat / Újrapróbálás N mp
/// múlva” (kattintásra azonnal próbálja).
class _ServerCard extends ConsumerStatefulWidget {
  const _ServerCard();

  @override
  ConsumerState<_ServerCard> createState() => _ServerCardState();
}

class _ServerCardState extends ConsumerState<_ServerCard> {
  Timer? _tick;

  @override
  void dispose() {
    _tick?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final status = ref.watch(connectionProvider);
    final session = ref.watch(sessionProvider).value;
    final name = session is LoggedIn ? session.serverName : '';
    if (!status.online) {
      _tick ??= Timer.periodic(const Duration(seconds: 1), (_) => setState(() {}));
    } else {
      _tick?.cancel();
      _tick = null;
    }
    final secs = status.nextRetry == null ? 0 : (status.nextRetry!.difference(DateTime.now()).inMilliseconds / 1000).ceil().clamp(0, 99);
    final online = status.online;
    return Semantics(
      button: !online,
      label: online ? 'Szerver online: $name' : 'Nincs kapcsolat a szerverrel. Újrapróbálás most.',
      child: GestureDetector(
        onTap: online ? null : () => ref.read(connectionProvider.notifier).check(),
        child: AnimatedContainer(
          duration: VelaMotion.base,
          padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s3, vertical: 10),
          decoration: BoxDecoration(
            color: online ? const Color(0x0DFFFFFF) : c.statusDanger.withValues(alpha: 0.12),
            borderRadius: BorderRadius.circular(VelaRadius.control),
            border: Border.all(color: online ? c.borderSubtle : c.statusDanger.withValues(alpha: 0.5)),
          ),
          child: Row(children: [
            StatusDot(color: online ? c.statusSuccess : c.statusDanger, size: 7),
            const SizedBox(width: VelaSpace.s3),
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(online ? 'Szerver online' : 'Nincs kapcsolat',
                    style: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w600, color: online ? c.textPrimary : const Color(0xFFFCA5A5))),
                Text(
                  online ? (name.isEmpty ? 'Zenetár szinkronban' : name) : (secs > 0 ? 'Újrapróbálás $secs mp múlva' : 'Újrapróbálás…'),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: VelaTypography.caption.copyWith(color: c.textMuted),
                ),
              ]),
            ),
          ]),
        ),
      ),
    );
  }
}
