/// Albumkártya (rácsban és vízszintes sorban) és a sorlista-változat.
library;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_ui/vela_ui.dart';

import '../actions/track_sheet.dart';
import '../shell/nav.dart';
import '../widgets.dart';
import 'album_page.dart';

/// Borító, cím, „előadó · év”, minőség. Koppintás: albumoldal; hosszú nyomás: műveletek.
class AlbumCard extends ConsumerWidget {
  const AlbumCard({super.key, required this.album, required this.size, this.subtitle});
  final AlbumSummary album;
  final double size;
  final String? subtitle;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final a = album;
    return Semantics(
      button: true,
      label: '${a.title}, ${a.artist.name}',
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: () => openPage(ref, AlbumPage(id: a.id)),
        onLongPress: () => showTrackSheet(context, ref, TrackTarget.album(a, ref)),
        child: SizedBox(
          width: size,
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Cover(a.cover, size: size, radius: 12),
            const SizedBox(height: 9),
            Row(children: [
              Flexible(child: Text(a.title, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary))),
              if (a.explicit) ...[const SizedBox(width: 6), const ExplicitMark(size: 14)],
            ]),
            const SizedBox(height: 2),
            Row(children: [
              Expanded(
                child: Text(subtitle ?? [a.artist.name, if (a.year != null) '${a.year}'].join(' · '),
                    maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
              ),
              const SizedBox(width: 6),
              QualityTag(a),
            ]),
          ]),
        ),
      ),
    );
  }
}

/// Album egy sorban (listanézet, keresés).
class AlbumRow extends ConsumerWidget {
  const AlbumRow({super.key, required this.album});
  final AlbumSummary album;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final a = album;
    return InkWell(
      onTap: () => openPage(ref, AlbumPage(id: a.id)),
      onLongPress: () => showTrackSheet(context, ref, TrackTarget.album(a, ref)),
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: pageMargin, vertical: 8),
        child: Row(children: [
          Cover(a.cover, size: 56, radius: 8),
          const SizedBox(width: 14),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Row(children: [
                Flexible(child: Text(a.title, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodyLg.copyWith(fontWeight: FontWeight.w500, color: c.textPrimary))),
                if (a.explicit) ...[const SizedBox(width: 6), const ExplicitMark(size: 14)],
              ]),
              const SizedBox(height: 2),
              Text([a.releaseType.label, a.artist.name, if (a.year != null) '${a.year}'].join(' · '),
                  maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
            ]),
          ),
          const SizedBox(width: 10),
          QualityTag(a),
        ]),
      ),
    );
  }
}

/// Albumok vízszintes sorban (kezdőlap, előadó).
class AlbumStrip extends StatelessWidget {
  const AlbumStrip({super.key, required this.albums, this.size = 150});
  final List<AlbumSummary> albums;
  final double size;

  @override
  Widget build(BuildContext context) => SizedBox(
        height: size + 58,
        child: ListView.separated(
          scrollDirection: Axis.horizontal,
          padding: const EdgeInsets.symmetric(horizontal: pageMargin),
          itemCount: albums.length,
          separatorBuilder: (_, _) => const SizedBox(width: 14),
          itemBuilder: (_, i) => AlbumCard(album: albums[i], size: size),
        ),
      );
}

/// Kétoszlopos albumrács egy görgethető nézetben (sliver).
class AlbumGridSliver extends StatelessWidget {
  const AlbumGridSliver({super.key, required this.albums});
  final List<AlbumSummary> albums;

  @override
  Widget build(BuildContext context) => SliverLayoutBuilder(builder: (context, box) {
        const gap = 14.0;
        final cols = box.crossAxisExtent > 600 ? 4 : (box.crossAxisExtent > 440 ? 3 : 2);
        final size = (box.crossAxisExtent - 2 * pageMargin - (cols - 1) * gap) / cols;
        return SliverPadding(
          padding: const EdgeInsets.symmetric(horizontal: pageMargin),
          sliver: SliverGrid(
            gridDelegate: SliverGridDelegateWithFixedCrossAxisCount(
              crossAxisCount: cols,
              crossAxisSpacing: gap,
              mainAxisSpacing: 18,
              mainAxisExtent: size + 54,
            ),
            delegate: SliverChildBuilderDelegate((_, i) => AlbumCard(album: albums[i], size: size), childCount: albums.length),
          ),
        );
      });
}
