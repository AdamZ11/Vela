import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart' show formatBytes;
import 'package:vela_ui/vela_ui.dart';

import '../shell/nav.dart';
import 'widgets.dart';

/// Albumoldal (H5): borító, cím, előadó · év · számok · hossz, formátum; számlista üvegpanelen,
/// jobbra a fájlinformáció.
class AlbumPage extends ConsumerWidget {
  const AlbumPage({super.key, required this.dest});
  final AlbumDest dest;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final detail = ref.watch(albumDetailProvider((dest.id, dest.versionId)));
    return switch (detail) {
      AsyncValue(:final value?) => _Album(detail: value, dest: dest),
      AsyncError(:final error) => LoadError(error: error, onRetry: () => ref.invalidate(albumDetailProvider((dest.id, dest.versionId)))),
      _ => const Center(child: SizedBox.square(dimension: 24, child: CircularProgressIndicator(strokeWidth: 2))),
    };
  }
}

class _Album extends ConsumerWidget {
  const _Album({required this.detail, required this.dest});
  final AlbumDetail detail;
  final AlbumDest dest;

  void _play(WidgetRef ref, {int start = 0, bool shuffle = false}) {
    ref.read(playerProvider.notifier).playTracks(detail.tracks, start: start, from: PlayingFrom(detail.album.title, 'album', albumId: detail.album.id), shuffle: shuffle);
  }

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final a = detail.album;
    final v = detail.version;
    final f = v ?? a;
    final favs = ref.watch(favoritesProvider).value;
    final fav = favs?.albums.contains(a.id) ?? false;
    final discs = detail.tracks.map((t) => t.discNo ?? 1).toSet();
    final multiDisc = discs.length > 1;
    final totalMs = detail.tracks.fold<int>(0, (s, t) => s + (t.durationMs ?? 0));

    final header = LayoutBuilder(builder: (context, box) {
      final size = box.maxWidth >= 900 ? 240.0 : 170.0;
      return Row(crossAxisAlignment: CrossAxisAlignment.end, children: [
        CoverBox(image: ref.watch(coverImageProvider(((v?.cover ?? a.cover), 512))), size: size, radius: VelaRadius.card, shadow: true),
        const SizedBox(width: VelaSpace.s8),
        Expanded(
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(a.releaseType.label.toUpperCase(), style: VelaTypography.labelCaps.copyWith(color: c.textSecondary)),
            const SizedBox(height: VelaSpace.s2),
            Text(a.title, maxLines: 2, overflow: TextOverflow.ellipsis, style: VelaTypography.hero.copyWith(color: c.textPrimary, fontSize: box.maxWidth >= 900 ? 56 : 40)),
            const SizedBox(height: VelaSpace.s2),
            Text.rich(
              TextSpan(children: [
                TextSpan(text: a.artist.name, style: TextStyle(color: c.textPrimary, fontWeight: FontWeight.w700)),
                TextSpan(text: [if ((v?.year ?? a.year) != null) ' · ${v?.year ?? a.year}', ' · ${detail.tracks.length} szám', ' · ${formatLongDuration(totalMs)}'].join()),
              ]),
              style: VelaTypography.bodyLg.copyWith(color: const Color(0xFFD4D4D8)),
            ),
            const SizedBox(height: VelaSpace.s3),
            Wrap(spacing: VelaSpace.s2, runSpacing: VelaSpace.s2, children: [
              FormatTag('${f.resolution} · ${_rate(f.sampleRate)}', tone: toneOfServer(f.quality)),
              FormatTag(f.codecLabel),
              FormatTag(_channels(v?.channels ?? a.channels)),
              if (v?.mqa ?? a.mqa) const MqaTag(),
              if (v?.explicit ?? a.explicit) const Padding(padding: EdgeInsets.only(top: 3), child: ExplicitMark()),
            ]),
            // Összevont album: a verziók egy kattintással választhatók (a „…” menüben is).
            if (detail.versions.length > 1) ...[
              const SizedBox(height: VelaSpace.s3),
              FilterChips<int>(
                options: [for (final ver in detail.versions) (ver.id, versionLabel(ver))],
                selected: detail.versionId,
                onSelected: (id) => ref.read(navProvider.notifier).replace(AlbumDest(a.id, versionId: id)),
              ),
            ],
            const SizedBox(height: VelaSpace.s5),
            Row(children: [
              VelaPlayButton(playing: false, size: 52, onPressed: detail.tracks.isEmpty ? null : () => _play(ref)),
              const SizedBox(width: VelaSpace.s3),
              VelaIconButton(icon: VelaIcons.shuffle, label: 'Keverve', size: 42, onPressed: detail.tracks.isEmpty ? null : () => _play(ref, shuffle: true)),
              const SizedBox(width: VelaSpace.s1),
              VelaIconButton.heart(
                filled: fav,
                label: fav ? 'Eltávolítás a kedvencek közül' : 'Kedvencekhez',
                size: 42,
                onPressed: () => ref.read(favoritesProvider.notifier).toggleAlbum(a.id).catchError((Object _) {}),
              ),
              const SizedBox(width: VelaSpace.s1),
              _MoreMenu(detail: detail, onAppend: () => ref.read(playerProvider.notifier).appendTracks(detail.tracks)),
            ]),
          ]),
        ),
      ]);
    });

    final rows = <Widget>[];
    int? disc;
    for (final (i, t) in detail.tracks.indexed) {
      if (multiDisc && t.discNo != disc) {
        disc = t.discNo;
        rows.add(Padding(
          padding: const EdgeInsets.fromLTRB(VelaSpace.s3, VelaSpace.s4, VelaSpace.s3, VelaSpace.s1),
          child: Text('${disc ?? 1}. LEMEZ', style: VelaTypography.labelCaps.copyWith(color: c.textSecondary)),
        ));
      }
      rows.add(TrackRow(track: t, number: t.trackNo ?? i + 1, showCover: false, fileColumn: true, onPlay: () => _play(ref, start: i)));
    }

    final info = GlassPanel(
      padding: const EdgeInsets.all(VelaSpace.s5),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Text('Fájlinformáció', style: VelaTypography.titleSm.copyWith(color: c.textPrimary)),
        const SizedBox(height: VelaSpace.s3),
        _InfoRow('Formátum', f.codecLabel == 'DSF' || f.codecLabel == 'DFF' ? '${f.codecLabel} (DSD Stream)' : f.codecLabel),
        _InfoRow('Mintavétel', f.dsd ? '${_rate(f.sampleRate)} · ${f.resolution}' : _rate(f.sampleRate)),
        _InfoRow('Bitmélység', f.dsd ? '1 bit' : '${f.bits ?? 16} bit'),
        _InfoRow('Csatornák', _channels(v?.channels ?? a.channels)),
        if (v != null) _InfoRow('Méret', formatBytes(v.totalBytes)),
        if (v?.label != null) _InfoRow('Kiadó', v!.label!),
        if (v?.catalogNumber != null) _InfoRow('Katalógusszám', v!.catalogNumber!),
        if (v != null && v.dir.isNotEmpty) ...[
          const SizedBox(height: VelaSpace.s3),
          Text('Elérési út', style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
          const SizedBox(height: VelaSpace.s1),
          SelectableText(v.dir, style: VelaTypography.mono.copyWith(color: c.textPrimary)),
        ],
      ]),
    );

    return LayoutBuilder(builder: (context, box) {
      final wide = box.maxWidth >= 1100;
      final list = GlassPanel(
        padding: const EdgeInsets.all(VelaSpace.s2),
        child: SortableTracks(
          tracks: detail.tracks,
          showCover: false,
          middle: 'Fájl',
          fileColumn: true,
          number: (t, i) => t.trackNo ?? i + 1,
          onPlay: (ordered, start) => ref
              .read(playerProvider.notifier)
              .playTracks(ordered, start: start, from: PlayingFrom(detail.album.title, 'album', albumId: detail.album.id)),
          unsorted: Column(children: rows),
        ),
      );
      return ListView(
        padding: const EdgeInsets.only(bottom: VelaSpace.s8),
        children: [
          header,
          const SizedBox(height: VelaSpace.s8),
          if (wide)
            Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Expanded(child: list),
              const SizedBox(width: VelaSpace.s5),
              SizedBox(width: 320, child: info),
            ])
          else ...[list, const SizedBox(height: VelaSpace.s5), info],
        ],
      );
    });
  }

  static String _rate(int hz) => hz >= 1000000
      ? '${(hz / 1e6).toStringAsFixed(4).replaceAll('.', ',')} MHz'
      : '${(hz / 1000) == (hz / 1000).roundToDouble() ? (hz ~/ 1000) : (hz / 1000).toStringAsFixed(1).replaceAll('.', ',')} kHz';

  static String _channels(int n) => switch (n) {
        1 => '1.0',
        2 => '2.0',
        6 => '5.1',
        8 => '7.1',
        _ => '$n csatorna',
      };
}

class _InfoRow extends StatelessWidget {
  const _InfoRow(this.label, this.value);
  final String label;
  final String value;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 7),
      child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Text(label, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
        const SizedBox(width: VelaSpace.s3),
        Expanded(child: Text(value, textAlign: TextAlign.right, style: VelaTypography.mono.copyWith(color: c.textPrimary))),
      ]),
    );
  }
}

/// „…”: a sor végére, és ha több verzió van, a verzió választása.
class _MoreMenu extends ConsumerWidget {
  const _MoreMenu({required this.detail, required this.onAppend});
  final AlbumDetail detail;
  final VoidCallback onAppend;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final nav = ref.read(navProvider.notifier);
    return MenuAnchor(
      style: MenuStyle(
        backgroundColor: WidgetStatePropertyAll(c.backgroundPopover),
        shape: WidgetStatePropertyAll(RoundedRectangleBorder(borderRadius: BorderRadius.circular(VelaRadius.card), side: BorderSide(color: c.borderDefault))),
      ),
      menuChildren: [
        MenuItemButton(
          leadingIcon: VelaSvgIcon(VelaIcons.queue, size: 16, color: c.textSecondary),
          onPressed: onAppend,
          child: const Text('A sor végére'),
        ),
        MenuItemButton(
          leadingIcon: VelaSvgIcon(VelaIcons.artist, size: 16, color: c.textSecondary),
          onPressed: () => nav.go(AlbumsDest(artistId: detail.album.artist.id, artistName: detail.album.artist.name)),
          child: Text('${detail.album.artist.name} albumai'),
        ),
        if (detail.versions.length > 1) ...[
          const Divider(),
          Padding(
            padding: const EdgeInsets.fromLTRB(VelaSpace.s4, VelaSpace.s2, VelaSpace.s4, VelaSpace.s1),
            child: Text('VERZIÓ', style: VelaTypography.labelCaps.copyWith(color: c.textMuted)),
          ),
          for (final v in detail.versions)
            MenuItemButton(
              leadingIcon: SizedBox(width: 16, child: v.id == detail.versionId ? VelaSvgIcon(VelaIcons.check, size: 14, color: c.actionAccent) : null),
              onPressed: () => nav.replace(AlbumDest(detail.album.id, versionId: v.id)),
              child: Text(versionLabel(v, long: true)),
            ),
        ],
      ],
      builder: (context, controller, _) =>
          VelaIconButton(icon: VelaIcons.more, label: 'További műveletek', size: 42, onPressed: () => controller.isOpen ? controller.close() : controller.open()),
    );
  }
}
