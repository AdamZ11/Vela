import 'dart:async';
import 'dart:math' as math;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../shell/nav.dart';
import 'home_page.dart' show playAlbum;
import 'widgets.dart';

/// A mix borítójának színei a hangulathoz.
MixArt mixArt(Mood m) => MixArt.values[m.index];

/// Egy napi mix lejátszása.
Future<void> playDailyMix(WidgetRef ref, MixSummary m) async {
  try {
    final d = await ref.read(apiProvider).dailyMix(m.mood);
    ref.read(playerProvider.notifier).playSuggestions(d.tracks, from: PlayingFrom('Napi mix: ${d.name}', 'mix'));
  } catch (e) {
    ref.read(toastProvider.notifier).show('A mix nem játszható', detail: e is ApiException ? e.message : '$e', tone: ToastTone.error);
  }
}

/// Végtelen rádió egy számból, albumból vagy előadóból; ha nem indul, a szigeten szól.
Future<void> startRadio(WidgetRef ref, {int? trackId, int? albumId, int? artistId, required String name}) async {
  final player = ref.read(playerProvider.notifier);
  final ok = await player.startRadio(trackId: trackId, albumId: albumId, artistId: artistId, name: name);
  if (!ok) {
    ref.read(toastProvider.notifier).show('A rádió nem indult el', detail: ref.read(playerProvider).notice?.text, tone: ToastTone.error);
  }
}

/// „A, B és mások”.
String mixArtists(List<String> a) => switch (a.length) {
      0 => '',
      1 => a[0],
      2 => '${a[0]} és ${a[1]}',
      _ => '${a[0]}, ${a[1]} és mások',
    };

/// Felfedezés: napi mixek, végtelen rádió, hangulat és tempó szerinti mix, „Mert sokat
/// hallgattad…”, ritkán hallgatott kincsek.
class DiscoverPage extends ConsumerWidget {
  const DiscoverPage({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final d = ref.watch(discoverProvider);
    return switch (d) {
      AsyncValue(:final value?) => _content(context, ref, value),
      AsyncError(:final error) => LoadError(error: error, onRetry: () => ref.invalidate(discoverProvider)),
      _ => const _Skeleton(),
    };
  }

  Widget _content(BuildContext context, WidgetRef ref, Discover d) {
    final c = context.vela;
    final nav = ref.read(navProvider.notifier);
    void open(AlbumSummary a) => nav.go(AlbumDest(a.id));
    void play(AlbumSummary a) => playAlbum(ref, a.id);
    return ListView(
      padding: const EdgeInsets.only(bottom: VelaSpace.s8),
      children: [
        _Header(analyzed: d.analyzed),
        const SizedBox(height: VelaSpace.s8),
        if (d.analyzed == 0)
          const EmptyNote(
            title: 'Még nincs elemzett dal',
            text: 'A javaslatok a zeneelemzés eredményeiből készülnek. Amint a szerver elemzett néhány dalt, itt megjelennek a napi mixek, a rádió és a hangulat szerinti válogatás.',
          )
        else ...[
          const SectionHeader('Napi mixek'),
          if (d.mixes.isEmpty)
            Text(
              'A napi mixekhez még kevés dal van elemezve (${groupedCount(d.analyzed)} / ${groupedCount(d.tracks)}).',
              style: VelaTypography.bodySm.copyWith(color: c.textSecondary),
            )
          else
            _MixRow(mixes: d.mixes),
          const SizedBox(height: VelaSpace.s10),
          LayoutBuilder(builder: (context, box) {
            if (box.maxWidth < 860) {
              return const Column(children: [_RadioCard(), SizedBox(height: VelaSpace.s5), _MoodCard(fill: false)]);
            }
            return const IntrinsicHeight(
              child: Row(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                Expanded(flex: 7, child: _RadioCard()),
                SizedBox(width: VelaSpace.s5),
                Expanded(flex: 4, child: _MoodCard(fill: true)),
              ]),
            );
          }),
          if (d.becauseAlbum != null && d.because.isNotEmpty) ...[
            const SizedBox(height: VelaSpace.s10),
            SectionHeader('Mert sokat hallgattad: ${d.becauseAlbum!.title}'),
            AlbumRow(albums: d.because, onOpen: open, onPlay: play),
          ],
          if (d.rare.isNotEmpty) ...[
            const SizedBox(height: VelaSpace.s10),
            const SectionHeader('Ritkán hallgatott kincsek'),
            AlbumRow(albums: d.rare, onOpen: open, onPlay: play),
          ],
        ],
      ],
    );
  }
}

class _Header extends StatelessWidget {
  const _Header({required this.analyzed});
  final int analyzed;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
      Padding(padding: const EdgeInsets.only(top: 12), child: VelaSvgIcon(VelaIcons.sparkle, size: 30, color: c.textPrimary, strokeWidth: 1.4)),
      const SizedBox(width: VelaSpace.s4),
      Expanded(
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Text('Felfedezés', style: VelaTypography.display.copyWith(fontSize: 40, color: c.textPrimary)),
          const SizedBox(height: VelaSpace.s1),
          Text(
            'Válogatások a hallgatásaid alapján. Minden javaslat a saját szervereden készül.',
            style: VelaTypography.body.copyWith(color: c.textSecondary),
          ),
        ]),
      ),
      const SizedBox(width: VelaSpace.s4),
      Padding(
        padding: const EdgeInsets.only(top: 14),
        child: Row(mainAxisSize: MainAxisSize.min, children: [
          const _Bars(height: 14),
          const SizedBox(width: VelaSpace.s2),
          Text('Elemezve: ${groupedCount(analyzed)} dal', style: VelaTypography.meta.copyWith(color: c.textSecondary)),
        ]),
      ),
    ]);
  }
}

/// A Vela négy színes sávja (az elemzés jele).
class _Bars extends StatelessWidget {
  const _Bars({required this.height});
  final double height;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final colors = [c.brandAmber, c.brandCoral, c.brandPink, c.brandViolet];
    const heights = [0.55, 1.0, 0.75, 0.45];
    return SizedBox(
      height: height,
      child: Row(crossAxisAlignment: CrossAxisAlignment.center, mainAxisSize: MainAxisSize.min, children: [
        for (var i = 0; i < 4; i++) ...[
          if (i > 0) SizedBox(width: height * 0.14),
          Container(width: height * 0.18, height: height * heights[i], decoration: BoxDecoration(color: colors[i], borderRadius: BorderRadius.circular(height))),
        ],
      ]),
    );
  }
}

class _MixRow extends StatelessWidget {
  const _MixRow({required this.mixes});
  final List<MixSummary> mixes;

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(builder: (context, box) {
      const gap = VelaSpace.s5;
      final w = math.min(220.0, (box.maxWidth - gap * 3) / 4);
      return Wrap(spacing: gap, runSpacing: VelaSpace.s6, children: [for (final m in mixes) SizedBox(width: w, child: MixCard(mix: m))]);
    });
  }
}

/// Egy napi mix kártyája: a hangulat színes borítója, rákattintva szól.
class MixCard extends ConsumerStatefulWidget {
  const MixCard({super.key, required this.mix});
  final MixSummary mix;

  @override
  ConsumerState<MixCard> createState() => MixCardState();
}

class MixCardState extends ConsumerState<MixCard> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final m = widget.mix;
    final art = mixArt(m.mood);
    void play() => playDailyMix(ref, m);
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: Semantics(
        button: true,
        label: 'Napi mix: ${m.name}, ${m.trackCount} dal. ${mixArtists(m.artists)}',
        child: GestureDetector(
          onTap: play,
          child: AnimatedSlide(
            duration: VelaMotion.base,
            curve: VelaMotion.standard,
            offset: Offset(0, _hover ? -0.02 : 0),
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              AnimatedContainer(
                duration: VelaMotion.base,
                decoration: BoxDecoration(
                  borderRadius: BorderRadius.circular(VelaRadius.card),
                  boxShadow: [BoxShadow(color: _hover ? art.top.withValues(alpha: 0.5) : const Color(0x73000000), blurRadius: _hover ? 36 : 20, offset: Offset(0, _hover ? 14 : 8))],
                ),
                child: Stack(children: [
                  if (m.covers.isEmpty) MixCover(art: art, kicker: 'NAPI MIX', label: m.name) else _Mosaic(covers: m.covers, art: art, label: m.name),
                  Positioned(
                    right: 10,
                    bottom: 10,
                    child: AnimatedOpacity(
                      duration: VelaMotion.fast,
                      opacity: _hover ? 1 : 0,
                      child: VelaPlayButton(playing: false, size: 42, onPressed: _hover ? play : null),
                    ),
                  ),
                ]),
              ),
              const SizedBox(height: VelaSpace.s3),
              if (m.covers.isNotEmpty)
                Text('Napi mix · ${m.name}', maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
              Text(mixArtists(m.artists), maxLines: m.covers.isEmpty ? 2 : 1, overflow: TextOverflow.ellipsis, style: VelaTypography.meta.copyWith(color: c.textSecondary)),
            ]),
          ),
        ),
      ),
    );
  }
}

/// A mix borítómozaikja (2×2 albumborító), bal alul a mix neve a hangulat színével.
class _Mosaic extends ConsumerWidget {
  const _Mosaic({required this.covers, required this.art, required this.label});
  final List<String> covers;
  final MixArt art;
  final String label;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final four = [for (var i = 0; i < 4; i++) covers[i % covers.length]];
    return ClipRRect(
      borderRadius: BorderRadius.circular(VelaRadius.card),
      child: AspectRatio(
        aspectRatio: 1,
        child: LayoutBuilder(builder: (context, box) {
          final half = box.maxWidth / 2;
          return Stack(children: [
            Column(children: [
              for (final row in [0, 2])
                Row(children: [
                  for (final k in [row, row + 1])
                    SizedBox.square(dimension: half, child: CoverBox(image: ref.watch(coverImageProvider((four[k], 256))), size: half, radius: 0)),
                ]),
            ]),
            Positioned(
              left: 8,
              bottom: 8,
              child: Container(
                padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 2),
                decoration: BoxDecoration(color: art.top, borderRadius: BorderRadius.circular(999)),
                child: Text(label, style: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w700, color: const Color(0xFF0A0A0C))),
              ),
            ),
          ]);
        }),
      ),
    );
  }
}

/// Kártya keret a rádióhoz és a hangulat-mixhez.
BoxDecoration _cardDecoration(VelaColorScheme c, {bool warm = false}) => BoxDecoration(
      gradient: warm ? const LinearGradient(colors: [Color(0x1FF5906B), Color(0x0AFFFFFF)], begin: Alignment.centerLeft, end: Alignment.centerRight) : null,
      color: warm ? null : const Color(0x0AFFFFFF),
      borderRadius: BorderRadius.circular(VelaRadius.panel),
      border: Border.all(color: c.borderSubtle),
    );

/// Végtelen rádió: kereső, a találatra kattintva indul.
class _RadioCard extends ConsumerStatefulWidget {
  const _RadioCard();

  @override
  ConsumerState<_RadioCard> createState() => _RadioCardState();
}

class _RadioCardState extends ConsumerState<_RadioCard> {
  final _field = TextEditingController();
  final _focus = FocusNode();
  Timer? _debounce;
  String _query = '';

  @override
  void dispose() {
    _debounce?.cancel();
    _field.dispose();
    _focus.dispose();
    super.dispose();
  }

  void _start({int? trackId, int? albumId, int? artistId, required String name}) {
    _field.clear();
    setState(() => _query = '');
    _focus.unfocus();
    unawaited(startRadio(ref, trackId: trackId, albumId: albumId, artistId: artistId, name: name));
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Container(
      padding: const EdgeInsets.all(VelaSpace.s6),
      decoration: _cardDecoration(c, warm: true),
      child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Padding(padding: const EdgeInsets.only(top: 32), child: VelaSvgIcon(VelaIcons.radio, size: 48, color: c.textPrimary, strokeWidth: 1.8)),
        const SizedBox(width: VelaSpace.s6),
        Expanded(
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text('Végtelen rádió', style: VelaTypography.h2.copyWith(color: c.textPrimary)),
            const SizedBox(height: VelaSpace.s2),
            Text(
              'Indítsd bármelyik dalból, előadóból vagy albumból. A Vela tempó, hangnem és hangulat szerint választja a következőt, és amíg szól, folyton hozzátesz.',
              style: VelaTypography.bodySm.copyWith(color: c.textSecondary),
            ),
            const SizedBox(height: VelaSpace.s4),
            TextField(
              controller: _field,
              focusNode: _focus,
              onChanged: (v) {
                _debounce?.cancel();
                _debounce = Timer(const Duration(milliseconds: 250), () {
                  if (mounted) setState(() => _query = v.trim());
                });
              },
              style: VelaTypography.bodySm.copyWith(color: c.textPrimary),
              decoration: InputDecoration(
                isDense: true,
                hintText: 'Dal, előadó vagy album',
                hintStyle: VelaTypography.bodySm.copyWith(color: c.textMuted),
                prefixIcon: Padding(padding: const EdgeInsets.symmetric(horizontal: 14), child: VelaSvgIcon(VelaIcons.search, size: 16, color: c.textSecondary)),
                prefixIconConstraints: const BoxConstraints(minWidth: 44),
                filled: true,
                fillColor: const Color(0x66000000),
                contentPadding: const EdgeInsets.symmetric(vertical: 12),
                border: OutlineInputBorder(borderRadius: BorderRadius.circular(VelaRadius.pill), borderSide: BorderSide(color: c.borderDefault)),
                enabledBorder: OutlineInputBorder(borderRadius: BorderRadius.circular(VelaRadius.pill), borderSide: BorderSide(color: c.borderDefault)),
                focusedBorder: OutlineInputBorder(borderRadius: BorderRadius.circular(VelaRadius.pill), borderSide: BorderSide(color: c.borderStrong)),
              ),
            ),
            if (_query.length >= 2) _Results(query: _query, onPick: _start),
          ]),
        ),
      ]),
    );
  }
}

class _Results extends ConsumerWidget {
  const _Results({required this.query, required this.onPick});
  final String query;
  final void Function({int? trackId, int? albumId, int? artistId, required String name}) onPick;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final r = ref.watch(searchProvider(query));
    Widget note(String text) =>
        Padding(padding: const EdgeInsets.only(top: VelaSpace.s3, left: VelaSpace.s4), child: Text(text, style: VelaTypography.meta.copyWith(color: c.textSecondary)));
    return switch (r) {
      AsyncValue(:final value?) when value.isEmpty => note('Nincs találat.'),
      AsyncValue(:final value?) => Padding(
          padding: const EdgeInsets.only(top: VelaSpace.s2),
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            for (final t in value.tracks.take(4))
              _ResultRow(icon: VelaIcons.note, title: t.title, sub: 'Dal · ${t.shownArtist}', onTap: () => onPick(trackId: t.id, name: t.title)),
            for (final a in value.albums.take(2))
              _ResultRow(icon: VelaIcons.disc, title: a.title, sub: '${a.releaseType.label} · ${a.artist.name}', onTap: () => onPick(albumId: a.id, name: a.title)),
            for (final a in value.artists.take(2))
              _ResultRow(icon: VelaIcons.artist, title: a.name, sub: 'Előadó', onTap: () => onPick(artistId: a.id, name: a.name)),
          ]),
        ),
      AsyncError() => note('A keresés nem sikerült.'),
      _ => note('Keresés…'),
    };
  }
}

class _ResultRow extends StatefulWidget {
  const _ResultRow({required this.icon, required this.title, required this.sub, required this.onTap});
  final VelaIcons icon;
  final String title;
  final String sub;
  final VoidCallback onTap;

  @override
  State<_ResultRow> createState() => _ResultRowState();
}

class _ResultRowState extends State<_ResultRow> {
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
        label: 'Rádió indítása: ${widget.title}',
        child: GestureDetector(
          onTap: widget.onTap,
          child: AnimatedContainer(
            duration: VelaMotion.fast,
            padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s4, vertical: VelaSpace.s2),
            decoration: BoxDecoration(color: _hover ? const Color(0x14FFFFFF) : Colors.transparent, borderRadius: BorderRadius.circular(10)),
            child: Row(children: [
              VelaSvgIcon(widget.icon, size: 16, color: c.textSecondary),
              const SizedBox(width: VelaSpace.s3),
              Expanded(
                child: Text.rich(
                  TextSpan(children: [
                    TextSpan(text: widget.title, style: TextStyle(color: c.textPrimary)),
                    TextSpan(text: '  ${widget.sub}', style: TextStyle(color: c.textMuted)),
                  ]),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: VelaTypography.bodySm,
                ),
              ),
              AnimatedOpacity(
                duration: VelaMotion.fast,
                opacity: _hover ? 1 : 0,
                child: Text('Rádió', style: VelaTypography.meta.copyWith(color: c.brandAmber)),
              ),
            ]),
          ),
        ),
      ),
    );
  }
}

/// Hangulat és tempó: chip, BPM-tartomány, „Mix készítése”.
class _MoodCard extends ConsumerStatefulWidget {
  const _MoodCard({required this.fill});

  /// A rádió mellett: kitölti a magasságot, a gomb alulra kerül.
  final bool fill;

  @override
  ConsumerState<_MoodCard> createState() => _MoodCardState();
}

class _MoodCardState extends ConsumerState<_MoodCard> {
  static const _defaults = {
    Mood.calm: RangeValues(70, 100),
    Mood.evening: RangeValues(75, 110),
    Mood.focus: RangeValues(85, 125),
    Mood.energy: RangeValues(115, 150),
  };

  Mood _mood = Mood.calm;
  RangeValues _range = _defaults[Mood.calm]!;
  bool _busy = false;

  String get _label => moodLabel(_mood).replaceRange(0, 1, moodLabel(_mood)[0].toUpperCase());
  String get _bpm => '${_range.start.round()}–${_range.end.round()} BPM';

  Future<void> _make() async {
    setState(() => _busy = true);
    try {
      final list = await ref.read(apiProvider).moodMix(_mood, bpmMin: _range.start, bpmMax: _range.end, limit: 40);
      if (list.isEmpty) {
        ref.read(toastProvider.notifier).show('Ebben a tempóban nincs ${moodLabel(_mood)} hangulatú dal', detail: 'Próbálj szélesebb tempótartományt.');
      } else {
        ref.read(playerProvider.notifier).playSuggestions(list, from: PlayingFrom('$_label · $_bpm', 'mix'));
      }
    } catch (e) {
      ref.read(toastProvider.notifier).show('A mix nem készült el', detail: e is ApiException ? e.message : '$e', tone: ToastTone.error);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Container(
      padding: const EdgeInsets.all(VelaSpace.s5),
      decoration: _cardDecoration(c),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Text('Hangulat és tempó', style: VelaTypography.titleSm.copyWith(color: c.textPrimary)),
        const SizedBox(height: VelaSpace.s4),
        FilterChips<Mood>(
          options: [for (final m in const [Mood.calm, Mood.evening, Mood.focus, Mood.energy]) (m, moodLabel(m).replaceRange(0, 1, moodLabel(m)[0].toUpperCase()))],
          selected: _mood,
          onSelected: (m) => setState(() {
            _mood = m;
            _range = _defaults[m]!;
          }),
        ),
        const SizedBox(height: VelaSpace.s4),
        Row(children: [
          Text('lassú', style: VelaTypography.meta.copyWith(color: c.textSecondary)),
          Expanded(child: Text(_bpm, textAlign: TextAlign.center, style: VelaTypography.mono.copyWith(color: c.textPrimary))),
          Text('gyors', style: VelaTypography.meta.copyWith(color: c.textSecondary)),
        ]),
        SliderTheme(
          data: SliderTheme.of(context).copyWith(
            trackHeight: 4,
            activeTrackColor: c.brandCoral,
            inactiveTrackColor: c.backgroundElevated,
            thumbColor: c.textPrimary,
            overlayColor: c.textPrimary.withValues(alpha: 0.1),
            activeTickMarkColor: Colors.transparent,
            inactiveTickMarkColor: Colors.transparent,
            rangeThumbShape: const RoundRangeSliderThumbShape(enabledThumbRadius: 7),
            showValueIndicator: ShowValueIndicator.never,
          ),
          child: RangeSlider(
            values: _range,
            min: 50,
            max: 180,
            divisions: 26,
            semanticFormatterCallback: (v) => '${v.round()} BPM',
            onChanged: (v) {
              if (v.end - v.start >= 5) setState(() => _range = v);
            },
          ),
        ),
        if (widget.fill) const Spacer() else const SizedBox(height: VelaSpace.s3),
        WideButton(label: 'Mix készítése', busy: _busy, onPressed: _busy ? null : _make),
      ]),
    );
  }
}

class _Skeleton extends StatelessWidget {
  const _Skeleton();

  @override
  Widget build(BuildContext context) => Shimmer(
        child: ListView(physics: const NeverScrollableScrollPhysics(), children: [
          const SkeletonBox(width: 320, height: 44),
          const SizedBox(height: VelaSpace.s10),
          const SkeletonBox(width: 160, height: 24),
          const SizedBox(height: VelaSpace.s4),
          Row(children: [for (var i = 0; i < 4; i++) ...[if (i > 0) const SizedBox(width: VelaSpace.s5), const SkeletonBox(width: 200, height: 200)]]),
          const SizedBox(height: VelaSpace.s10),
          const SkeletonBox(height: 200),
        ]),
      );
}
