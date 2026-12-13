import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import 'widgets.dart';

enum TrackSort {
  added('Nemrég hozzáadva'),
  title('Cím'),
  artist('Előadó'),
  album('Album'),
  year('Év'),
  duration('Hossz');

  const TrackSort(this.label);
  final String label;
}

/// Dalok: minden szám egy listában (R4), szűrőmező, rendezés, minőségszűrő; görgetésre
/// fokozatosan töltődik.
class TracksPage extends ConsumerStatefulWidget {
  const TracksPage({super.key});

  @override
  ConsumerState<TracksPage> createState() => _TracksPageState();
}

class _TracksPageState extends ConsumerState<TracksPage> {
  final _filter = TextEditingController();
  Timer? _debounce;
  Quality? _quality;
  TrackSort _sort = TrackSort.added;

  /// Az oszlopfejről választott rendezés; ha van, a [_sort] helyett ez számít.
  ColumnSort? _column;
  late PagedList<Track> _list = _make();

  PagedList<Track> _make() {
    final api = ref.read(apiProvider);
    final q = _filter.text.trim();
    final quality = _quality;
    final sort = _sort;
    final column = _column;
    final list = PagedList<Track>(pageSize: 200, (offset, limit) async {
      try {
        return await api.tracks(q: q.isEmpty ? null : q, quality: quality, sort: sort.name, by: column?.column.param, desc: column?.descending ?? false, limit: limit, offset: offset);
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
  void dispose() {
    _debounce?.cancel();
    _filter.dispose();
    _list.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    ref.listen(libraryEpochProvider, (_, _) => _reload());
    return ListenableBuilder(
      listenable: _list,
      builder: (context, _) {
        final items = _list.items;
        return NotificationListener<ScrollNotification>(
          onNotification: (n) {
            if (n.metrics.pixels > n.metrics.maxScrollExtent - 1200) _list.more();
            return false;
          },
          child: CustomScrollView(slivers: [
            SliverToBoxAdapter(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                PageTitle(
                  'Dalok',
                  count: _list.total == null ? null : '${_list.total} szám',
                  trailing: Row(mainAxisSize: MainAxisSize.min, children: [
                    SizedBox(
                      width: 240,
                      child: TextField(
                        controller: _filter,
                        onChanged: (_) {
                          _debounce?.cancel();
                          _debounce = Timer(const Duration(milliseconds: 300), _reload);
                        },
                        style: VelaTypography.bodySm.copyWith(color: c.textPrimary),
                        decoration: InputDecoration(
                          isDense: true,
                          hintText: 'Szűrés a dalok között',
                          hintStyle: VelaTypography.bodySm.copyWith(color: c.textMuted),
                          filled: true,
                          fillColor: const Color(0x4D000000),
                          prefixIcon: Padding(padding: const EdgeInsets.symmetric(horizontal: 10), child: VelaSvgIcon(VelaIcons.search, size: 15, color: c.textSecondary)),
                          prefixIconConstraints: const BoxConstraints(minWidth: 34),
                          contentPadding: const EdgeInsets.symmetric(vertical: 10),
                          enabledBorder: OutlineInputBorder(borderRadius: BorderRadius.circular(VelaRadius.pill), borderSide: BorderSide(color: c.borderSubtle)),
                          focusedBorder: OutlineInputBorder(borderRadius: BorderRadius.circular(VelaRadius.pill), borderSide: BorderSide(color: c.actionAccent)),
                        ),
                      ),
                    ),
                    const SizedBox(width: VelaSpace.s3),
                    PopupMenuButton<TrackSort>(
                      tooltip: 'Rendezés',
                      initialValue: _sort,
                      color: c.backgroundPopover,
                      onSelected: (s) {
                        _sort = s;
                        _column = null;
                        _reload();
                      },
                      itemBuilder: (_) => [for (final s in TrackSort.values) PopupMenuItem(value: s, child: Text(s.label))],
                      child: Container(
                        padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s4, vertical: 10),
                        decoration: BoxDecoration(color: const Color(0x4D000000), borderRadius: BorderRadius.circular(VelaRadius.pill), border: Border.all(color: c.borderSubtle)),
                        child: Row(mainAxisSize: MainAxisSize.min, children: [
                          Text('Rendezés: ', style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
                          Text(_sort.label, style: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
                          const SizedBox(width: VelaSpace.s2),
                          VelaSvgIcon(VelaIcons.chevronDown, size: 14, color: c.textSecondary),
                        ]),
                      ),
                    ),
                  ]),
                ),
                const SizedBox(height: VelaSpace.s5),
                FilterChips<Quality?>(
                  options: qualityFilters,
                  selected: _quality,
                  onSelected: (q) {
                    _quality = q;
                    _reload();
                  },
                ),
                const SizedBox(height: VelaSpace.s6),
              ]),
            ),
            if (_list.error != null && items.isEmpty)
              SliverFillRemaining(hasScrollBody: false, child: LoadError(error: _list.error!, onRetry: _list.reset))
            else if (_list.isEmpty)
              SliverFillRemaining(
                hasScrollBody: false,
                child: EmptyNote(
                  title: 'Nincs találat',
                  text: _filter.text.trim().isEmpty && _quality == null ? 'A zenetárban még nincs dal.' : 'Ezekkel a szűrőkkel nincs dal.',
                ),
              )
            else if (items.isEmpty)
              SliverToBoxAdapter(child: Shimmer(child: Column(children: [for (var i = 0; i < 8; i++) const Padding(padding: EdgeInsets.all(8), child: SkeletonBox(height: 40))])))
            else
              SliverToBoxAdapter(
                child: GlassPanel(
                  padding: const EdgeInsets.all(VelaSpace.s2),
                  child: Column(children: [
                    TrackHeader(
                      sort: _column,
                      onSort: (col) {
                        _column = ColumnSort.next(_column, col);
                        _reload();
                      },
                    ),
                    for (final (i, t) in items.indexed)
                      TrackRow(
                        track: t,
                        number: i + 1,
                        onPlay: () => ref.read(playerProvider.notifier).playTracks(items, start: i, from: const PlayingFrom('Dalok', 'lista')),
                      ),
                  ]),
                ),
              ),
            SliverToBoxAdapter(
              child: Padding(
                padding: const EdgeInsets.symmetric(vertical: VelaSpace.s6),
                child: Center(
                  child: _list.loading && items.isNotEmpty
                      ? SizedBox.square(dimension: 22, child: CircularProgressIndicator(strokeWidth: 2, color: c.textSecondary))
                      : const SizedBox(),
                ),
              ),
            ),
          ]),
        );
      },
    );
  }
}
