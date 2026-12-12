import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../shell/nav.dart';
import 'home_page.dart' show playAlbum;
import 'widgets.dart';

/// Albumok: rács (G4) vagy lista (G5), rendezés, minőségszűrő; az app megjegyzi a nézetet.
class AlbumsPage extends ConsumerStatefulWidget {
  const AlbumsPage({super.key, required this.dest});
  final AlbumsDest dest;

  @override
  ConsumerState<AlbumsPage> createState() => _AlbumsPageState();
}

class _AlbumsPageState extends ConsumerState<AlbumsPage> {
  Quality? _quality;
  ReleaseGroup? _release;
  late PagedList<AlbumSummary> _list = _make();

  PagedList<AlbumSummary> _make() {
    final api = ref.read(apiProvider);
    final sort = ref.read(albumPrefsProvider).sort;
    final artistId = widget.dest.artistId;
    final quality = _quality;
    final release = _release;
    final list = PagedList<AlbumSummary>((offset, limit) async {
      try {
        return await api.albums(quality: quality, release: release, sort: sort.name, artistId: artistId, limit: limit, offset: offset);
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
  }

  @override
  void didUpdateWidget(AlbumsPage old) {
    super.didUpdateWidget(old);
    if (old.dest != widget.dest) _reload();
  }

  @override
  void dispose() {
    _list.dispose();
    super.dispose();
  }

  bool _onScroll(ScrollNotification n) {
    if (n.metrics.pixels > n.metrics.maxScrollExtent - 800) _list.more();
    return false;
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final prefs = ref.watch(albumPrefsProvider);
    ref.listen(albumPrefsProvider.select((p) => p.sort), (_, _) => _reload());
    ref.listen(libraryEpochProvider, (_, _) => _reload());
    final nav = ref.read(navProvider.notifier);
    final artist = widget.dest.artistName;

    return ListenableBuilder(
      listenable: _list,
      builder: (context, _) {
        final items = _list.items;
        final total = _list.total;
        return NotificationListener<ScrollNotification>(
          onNotification: _onScroll,
          child: CustomScrollView(
            slivers: [
              SliverToBoxAdapter(
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  PageTitle(
                    artist ?? 'Albumok',
                    count: total == null ? null : '$total album',
                    trailing: Row(mainAxisSize: MainAxisSize.min, children: [
                      _SortMenu(selected: prefs.sort, onSelected: ref.read(albumPrefsProvider.notifier).setSort),
                      const SizedBox(width: VelaSpace.s3),
                      Segmented<AlbumView>(
                        options: const [(AlbumView.grid, 'Rács'), (AlbumView.list, 'Lista')],
                        selected: prefs.view,
                        onSelected: ref.read(albumPrefsProvider.notifier).setView,
                      ),
                    ]),
                  ),
                  const SizedBox(height: VelaSpace.s5),
                  Wrap(spacing: VelaSpace.s3, runSpacing: VelaSpace.s2, crossAxisAlignment: WrapCrossAlignment.center, children: [
                    FilterChips<Quality?>(
                      options: qualityFilters,
                      selected: _quality,
                      onSelected: (q) {
                        _quality = q;
                        _reload();
                      },
                    ),
                    Container(width: 1, height: 22, color: c.borderDefault),
                    FilterChips<ReleaseGroup?>(
                      options: releaseFilters,
                      selected: _release,
                      onSelected: (r) {
                        _release = r;
                        _reload();
                      },
                    ),
                    if (artist != null)
                      InputChip(
                        label: Text('Előadó: $artist'),
                        onDeleted: () => nav.go(const AlbumsDest()),
                        deleteButtonTooltipMessage: 'Szűrő törlése',
                        backgroundColor: const Color(0x14FFFFFF),
                        side: BorderSide(color: c.borderDefault),
                        shape: const StadiumBorder(),
                        labelStyle: VelaTypography.bodySm.copyWith(color: c.textPrimary),
                      ),
                  ]),
                  const SizedBox(height: VelaSpace.s6),
                ]),
              ),
              if (_list.error != null && items.isEmpty)
                SliverFillRemaining(hasScrollBody: false, child: LoadError(error: _list.error!, onRetry: _list.reset))
              else if (_list.isEmpty)
                SliverFillRemaining(
                  hasScrollBody: false,
                  child: EmptyNote(
                    title: _quality == null && _release == null ? 'Nincs album' : 'Nincs ilyen album',
                    text: _quality == null && _release == null
                        ? 'A zenetárban még nincs album.'
                        : 'Ezekkel a szűrőkkel nincs album. Válassz másikat.',
                  ),
                )
              else if (prefs.view == AlbumView.grid)
                albumGrid(items, onOpen: (a) => nav.go(AlbumDest(a.id)), onPlay: (a) => playAlbum(ref, a.id))
              else ...[
                const SliverToBoxAdapter(child: _ListHeader()),
                SliverList.builder(
                  itemCount: items.length,
                  itemBuilder: (context, i) => _AlbumListRow(album: items[i], onOpen: () => nav.go(AlbumDest(items[i].id))),
                ),
              ],
              SliverToBoxAdapter(
                child: Padding(
                  padding: const EdgeInsets.symmetric(vertical: VelaSpace.s6),
                  child: Center(
                    child: _list.loading
                        ? SizedBox.square(dimension: 22, child: CircularProgressIndicator(strokeWidth: 2, color: c.textSecondary))
                        : _list.error != null && items.isNotEmpty
                            ? TextButton(onPressed: _list.more, child: const Text('Hiba történt – újra'))
                            : const SizedBox(),
                  ),
                ),
              ),
            ],
          ),
        );
      },
    );
  }
}

class _SortMenu extends StatelessWidget {
  const _SortMenu({required this.selected, required this.onSelected});
  final AlbumSort selected;
  final ValueChanged<AlbumSort> onSelected;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return MenuAnchor(
      style: MenuStyle(
        backgroundColor: WidgetStatePropertyAll(c.backgroundPopover),
        shape: WidgetStatePropertyAll(RoundedRectangleBorder(borderRadius: BorderRadius.circular(VelaRadius.card), side: BorderSide(color: c.borderDefault))),
      ),
      menuChildren: [
        for (final s in AlbumSort.values)
          MenuItemButton(
            leadingIcon: SizedBox(width: 16, child: s == selected ? VelaSvgIcon(VelaIcons.check, size: 14, color: c.actionAccent) : null),
            onPressed: () => onSelected(s),
            child: Text(s.label),
          ),
      ],
      builder: (context, controller, _) => OutlinedButton(
        onPressed: () => controller.isOpen ? controller.close() : controller.open(),
        style: OutlinedButton.styleFrom(
          foregroundColor: c.textPrimary,
          backgroundColor: const Color(0x4D000000),
          side: BorderSide(color: c.borderSubtle),
          shape: const StadiumBorder(),
          padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s4, vertical: VelaSpace.s3),
        ),
        child: Row(mainAxisSize: MainAxisSize.min, children: [
          Text('Rendezés: ', style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
          Text(selected.label, style: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w600)),
          const SizedBox(width: VelaSpace.s2),
          VelaSvgIcon(VelaIcons.chevronDown, size: 14, color: c.textSecondary),
        ]),
      ),
    );
  }
}

class _ListHeader extends StatelessWidget {
  const _ListHeader();

  @override
  Widget build(BuildContext context) {
    final st = VelaTypography.labelCaps.copyWith(color: context.vela.textMuted);
    return Padding(
      padding: const EdgeInsets.fromLTRB(VelaSpace.s3, 0, VelaSpace.s3, VelaSpace.s2),
      child: Row(children: [
        const SizedBox(width: 56),
        Expanded(flex: 5, child: Text('ALBUM', style: st)),
        Expanded(flex: 4, child: Text('ELŐADÓ', style: st)),
        SizedBox(width: 60, child: Text('ÉV', style: st)),
        SizedBox(width: 150, child: Text('FORMÁTUM', style: st)),
        SizedBox(width: 110, child: Text('MINŐSÉG', style: st)),
        SizedBox(width: 70, child: Text('HOSSZ', textAlign: TextAlign.right, style: st)),
        SizedBox(width: 110, child: Text('HOZZÁADVA', textAlign: TextAlign.right, style: st)),
      ]),
    );
  }
}

class _AlbumListRow extends ConsumerStatefulWidget {
  const _AlbumListRow({required this.album, required this.onOpen});
  final AlbumSummary album;
  final VoidCallback onOpen;

  @override
  ConsumerState<_AlbumListRow> createState() => _AlbumListRowState();
}

class _AlbumListRowState extends ConsumerState<_AlbumListRow> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final a = widget.album;
    final added = a.addedAt?.toLocal();
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: GestureDetector(
        onTap: widget.onOpen,
        onDoubleTap: () => playAlbum(ref, a.id),
        child: AnimatedContainer(
          duration: VelaMotion.fast,
          height: 56,
          padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s3),
          decoration: BoxDecoration(color: _hover ? const Color(0x0FFFFFFF) : Colors.transparent, borderRadius: BorderRadius.circular(VelaRadius.control)),
          child: Row(children: [
            CoverBox(image: ref.watch(coverImageProvider((a.cover, 128))), size: 40),
            const SizedBox(width: VelaSpace.s4),
            Expanded(
              flex: 5,
              child: Row(children: [
                Flexible(child: Text(a.title, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary))),
                if (a.explicit) ...[const SizedBox(width: VelaSpace.s2), const ExplicitMark(size: 14)],
              ]),
            ),
            Expanded(flex: 4, child: Text(a.artist.name, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodySm.copyWith(color: c.textSecondary))),
            SizedBox(width: 60, child: Text(a.year?.toString() ?? '–', style: VelaTypography.mono.copyWith(color: c.textSecondary))),
            SizedBox(width: 150, child: Align(alignment: Alignment.centerLeft, child: FormatTag(formatTagText(a), tone: toneOfServer(a.quality)))),
            SizedBox(width: 110, child: Text(a.mqa ? '${a.quality.label} · MQA' : a.quality.label, style: VelaTypography.bodySm.copyWith(color: c.textSecondary))),
            SizedBox(width: 70, child: Text(formatDurationMs(a.durationMs), textAlign: TextAlign.right, style: VelaTypography.mono.copyWith(color: c.textSecondary))),
            SizedBox(
              width: 110,
              child: Text(
                added == null ? '' : '${added.year}. ${added.month.toString().padLeft(2, '0')}. ${added.day.toString().padLeft(2, '0')}.',
                textAlign: TextAlign.right,
                style: VelaTypography.mono.copyWith(color: c.textMuted),
              ),
            ),
          ]),
        ),
      ),
    );
  }
}
