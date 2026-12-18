import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import 'track_menu.dart';

/// A minőségi szűrők (kezdőlap, albumok, dalok).
const qualityFilters = <(Quality?, String)>[
  (null, 'Összes'),
  (Quality.hires, 'Hi-Res'),
  (Quality.dsd, 'DSD'),
  (Quality.cd, 'CD-minőség'),
  (Quality.lossy, 'Veszteséges'),
  (Quality.mqa, 'MQA'),
];

/// A kiadás típusa szerinti szűrő (albumok).
final releaseFilters = <(ReleaseGroup?, String)>[
  (null, 'Minden kiadás'),
  for (final g in ReleaseGroup.values) (g, g.title),
];

/// Egy albumverzió neve a választóban: `FLAC 24/96 · 2021`; hosszan a kiadóval is.
String versionLabel(AlbumVersion v, {bool long = false}) =>
    [v.format, if (v.mqa) 'MQA', if (v.year != null) '${v.year}', if (long && v.label != null) v.label!].join(' · ');

/// A formátumcímke szövege: `DSF · DSD128`, `FLAC · 24/96`.
String formatTagText(AudioFormat f) => f.codecLabel == f.resolution ? f.format : '${f.codecLabel} · ${f.resolution}';

/// Oldalcím a szám mellett („Albumok  230 album”).
/// A Gyűjteményem kerete jelzi vele, hogy a fülsor fölött már ott a cím: az oldalak saját nagy
/// címe ilyenkor elmarad, a darabszám és a vezérlők maradnak.
class InCollection extends InheritedWidget {
  const InCollection({super.key, required super.child});
  static bool of(BuildContext context) => context.dependOnInheritedWidgetOfExactType<InCollection>() != null;
  @override
  bool updateShouldNotify(InCollection oldWidget) => false;
}

class PageTitle extends StatelessWidget {
  const PageTitle(this.title, {super.key, this.count, this.trailing});
  final String title;
  final String? count;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    if (InCollection.of(context)) {
      return Row(children: [
        Expanded(child: Text(count ?? '', style: VelaTypography.body.copyWith(color: c.textSecondary))),
        if (trailing != null) ...[const SizedBox(width: VelaSpace.s4), trailing!],
      ]);
    }
    return Row(
      crossAxisAlignment: CrossAxisAlignment.end,
      children: [
        Expanded(
          child: Row(crossAxisAlignment: CrossAxisAlignment.end, children: [
            Flexible(child: Text(title, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.display.copyWith(fontSize: 40, color: c.textPrimary))),
            if (count != null) ...[
              const SizedBox(width: VelaSpace.s3),
              Padding(padding: const EdgeInsets.only(bottom: 8), child: Text(count!, style: VelaTypography.body.copyWith(color: c.textSecondary))),
            ],
          ]),
        ),
        if (trailing != null) ...[const SizedBox(width: VelaSpace.s4), trailing!],
      ],
    );
  }
}

/// Szakaszcím jobbra „Összes” hivatkozással.
class SectionHeader extends StatelessWidget {
  const SectionHeader(this.title, {super.key, this.onAll});
  final String title;
  final VoidCallback? onAll;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Padding(
      padding: const EdgeInsets.only(bottom: VelaSpace.s4),
      child: Row(children: [
        Text(title, style: VelaTypography.title.copyWith(color: c.textPrimary)),
        const Spacer(),
        if (onAll != null)
          TextButton(
            onPressed: onAll,
            style: TextButton.styleFrom(foregroundColor: c.brandAmber, textStyle: VelaTypography.bodySm.copyWith(decoration: TextDecoration.underline)),
            child: const Text('Összes'),
          ),
      ]),
    );
  }
}

/// Albumkártya (G4): fénylő borító, cím, előadó · év, formátumcímke. Rámutatva megemelkedik.
class AlbumCard extends ConsumerStatefulWidget {
  const AlbumCard({super.key, required this.album, required this.onOpen, this.onPlay});
  final AlbumSummary album;
  final VoidCallback onOpen;
  final VoidCallback? onPlay;

  @override
  ConsumerState<AlbumCard> createState() => _AlbumCardState();
}

class _AlbumCardState extends ConsumerState<AlbumCard> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final a = widget.album;
    final cover = ref.watch(coverImageProvider((a.cover, 256)));
    final glow = _hover && a.cover != null ? ref.watch(serverCoverColorProvider(a.cover!)).value : null;
    return ContextMenuArea(
      target: () => MenuTarget(
        load: () async => (await ref.read(albumDetailProvider((a.id, null)).future)).tracks,
        album: a,
        artist: a.artist,
        from: PlayingFrom(a.title, 'album', albumId: a.id),
        play: widget.onPlay,
      ),
      child: MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: Semantics(
        button: true,
        label: '${a.title}, ${a.artist.name}${a.year != null ? ', ${a.year}' : ''}, ${a.format}',
        child: GestureDetector(
          onTap: widget.onOpen,
          onDoubleTap: widget.onPlay,
          child: AnimatedSlide(
            duration: VelaMotion.base,
            curve: VelaMotion.standard,
            offset: Offset(0, _hover ? -0.02 : 0),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                AspectRatio(
                  aspectRatio: 1,
                  child: AnimatedContainer(
                    duration: VelaMotion.base,
                    decoration: BoxDecoration(
                      borderRadius: BorderRadius.circular(VelaRadius.card),
                      boxShadow: [
                        BoxShadow(
                          color: (glow ?? Colors.black).withValues(alpha: glow != null ? 0.55 : 0.45),
                          blurRadius: _hover ? 36 : 20,
                          offset: Offset(0, _hover ? 14 : 8),
                        ),
                      ],
                    ),
                    child: LayoutBuilder(
                      builder: (context, box) => Stack(fit: StackFit.expand, children: [
                        CoverBox(image: cover, size: box.maxWidth, radius: VelaRadius.card),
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
                  ),
                ),
                const SizedBox(height: VelaSpace.s3),
                Row(children: [
                  Flexible(child: Text(a.title, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary))),
                  if (a.explicit) ...[const SizedBox(width: VelaSpace.s2), const ExplicitMark(size: 14)],
                ]),
                Text(
                  [a.artist.name, if (a.year != null) '${a.year}'].join(' · '),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: VelaTypography.meta.copyWith(color: c.textSecondary),
                ),
                const SizedBox(height: VelaSpace.s2),
                Row(children: [
                  Flexible(child: FormatTag(formatTagText(a), tone: toneOfServer(a.quality))),
                  if (a.mqa) ...[const SizedBox(width: VelaSpace.s2), const MqaTag()],
                ]),
              ],
            ),
          ),
        ),
      ),
      ),
    );
  }
}

/// Albumrács (G4): a hely kitöltésével, legfeljebb 200 px-es kártyák.
SliverGrid albumGrid(List<AlbumSummary> albums, {required void Function(AlbumSummary) onOpen, void Function(AlbumSummary)? onPlay}) => SliverGrid(
      gridDelegate: const SliverGridDelegateWithMaxCrossAxisExtent(
        maxCrossAxisExtent: 210,
        mainAxisSpacing: VelaSpace.s6,
        crossAxisSpacing: VelaSpace.s5,
        childAspectRatio: 0.66,
      ),
      delegate: SliverChildBuilderDelegate(
        (context, i) => AlbumCard(album: albums[i], onOpen: () => onOpen(albums[i]), onPlay: onPlay == null ? null : () => onPlay(albums[i])),
        childCount: albums.length,
      ),
    );

/// Vízszintes albumsor (kezdőlap): egy sornyi kártya.
class AlbumRow extends StatelessWidget {
  const AlbumRow({super.key, required this.albums, required this.onOpen, this.onPlay});
  final List<AlbumSummary> albums;
  final void Function(AlbumSummary) onOpen;
  final void Function(AlbumSummary)? onPlay;

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(builder: (context, box) {
      const gap = VelaSpace.s5;
      final n = math.max(2, ((box.maxWidth + gap) / (180 + gap)).floor());
      final w = (box.maxWidth - gap * (n - 1)) / n;
      final shown = albums.take(n).toList();
      return Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          for (final (i, a) in shown.indexed) ...[
            if (i > 0) const SizedBox(width: gap),
            SizedBox(width: w, child: AlbumCard(album: a, onOpen: () => onOpen(a), onPlay: onPlay == null ? null : () => onPlay!(a))),
          ],
        ],
      );
    });
  }
}

/// A szerver száma szól-e most (a sorokon a kiemeléshez).
final playingTrackIdProvider = Provider<(int?, bool)>((ref) {
  final s = ref.watch(playerProvider);
  return (s.current?.track?.id, s.playing);
});

/// Egy dal sora (R4): sorszám (vagy borító), cím és előadó, album, formátum, idő.
/// Dupla kattintásra lejátszás innen.
/// A sorszám oszlopa (nagyobb szám, a helyén a lejátszás gomb).
const _numberWidth = 44.0;

/// A kijelölt számsor (egyszerre egy): kattintásra kijelöl, másikra kattintva az lesz kijelölve.
final selectedRowProvider = NotifierProvider<SelectedRow, Object?>(SelectedRow.new);

class SelectedRow extends Notifier<Object?> {
  @override
  Object? build() => null;
  void select(Object row) => state = row;
  void clear([Object? row]) {
    if (row == null || state == row) state = null;
  }
}

class TrackRow extends ConsumerStatefulWidget {
  const TrackRow({
    super.key,
    required this.track,
    required this.number,
    required this.onPlay,
    this.showCover = true,
    this.showAlbum = true,
    this.fileColumn = false,
    this.menu,
    this.leading,
    this.showAnalysis = true,
  });

  final Track track;
  final int number;

  /// A tempó, a hangnem és a hangosság oszlopa.
  final bool showAnalysis;
  final VoidCallback onPlay;
  final bool showCover;
  final bool showAlbum;

  /// Az albumoldalon a fájl adatai az album helyett („DSF · 5,6 MHz · 1 bit”).
  final bool fileColumn;

  /// A jobb klikkes menü; alapból a szám menüje, a „Lejátszás” az [onPlay].
  final MenuTarget Function()? menu;

  /// A sor elejére (pl. fogantyú a listák rendezéséhez).
  final Widget? leading;

  @override
  ConsumerState<TrackRow> createState() => _TrackRowState();
}

class _TrackRowState extends ConsumerState<TrackRow> {
  bool _hover = false;
  final _focus = FocusNode(debugLabel: 'számsor');

  @override
  void dispose() {
    _focus.dispose();
    super.dispose();
  }

  /// Billentyűk a kijelölt soron: Enter lejátszás, Q a sorhoz, L kedvenc, I fájlinformáció, Esc vissza.
  KeyEventResult _key(FocusNode _, KeyEvent e) {
    if (e is! KeyDownEvent) return KeyEventResult.ignored;
    final t = widget.track;
    final k = e.logicalKey;
    if (k == LogicalKeyboardKey.escape) {
      ref.read(selectedRowProvider.notifier).clear(this);
    } else if (k == LogicalKeyboardKey.enter) {
      widget.onPlay();
    } else if (k == LogicalKeyboardKey.keyQ) {
      ref.read(playerProvider.notifier).appendTracks([t]);
    } else if (k == LogicalKeyboardKey.keyL) {
      unawaited(ref.read(favoritesProvider.notifier).toggleTrack(t.id).catchError((Object _) {}));
    } else if (k == LogicalKeyboardKey.keyI) {
      unawaited(showTrackInfo(context, t));
    } else {
      return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final t = widget.track;
    final (playingId, playing) = ref.watch(playingTrackIdProvider);
    final current = playingId == t.id;
    final titleColor = current ? c.actionAccentText : c.textPrimary;
    final row = _row(context, t, current, playing, titleColor);
    // Húzható az oldalsáv listáira (a húzással rendezhető listákon nem: ott a fogantyú húz).
    if (widget.leading != null) return row;
    return Draggable<Track>(
      data: t,
      dragAnchorStrategy: pointerDragAnchorStrategy,
      feedback: Material(
        color: Colors.transparent,
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
          decoration: BoxDecoration(color: c.backgroundPopover, borderRadius: BorderRadius.circular(VelaRadius.control), boxShadow: VelaElevation.floating),
          child: Text(t.title, style: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
        ),
      ),
      child: row,
    );
  }

  Widget _row(BuildContext context, Track t, bool current, bool playing, Color titleColor) {
    final c = context.vela;
    final selected = ref.watch(selectedRowProvider) == this;
    return TapRegion(
      // Máshová kattintva a kijelölés eltűnik (a jobb klikkes menüben tett kattintás nem számít).
      onTapOutside: (_) {
        if (!selected || openContextMenus.value > 0) return;
        ref.read(selectedRowProvider.notifier).clear(this);
      },
      child: Focus(
      focusNode: _focus,
      onKeyEvent: selected ? _key : null,
      child: Listener(
      onPointerDown: (_) {
        ref.read(selectedRowProvider.notifier).select(this);
        _focus.requestFocus();
      },
      child: ContextMenuArea(
      target: widget.menu ?? () => MenuTarget.track(t, play: widget.onPlay),
      child: MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: Semantics(
        button: true,
        label: '${t.title}, ${t.shownArtist}${current ? ', most szól' : ''}',
        hint: 'Dupla kattintás: lejátszás innen',
        child: GestureDetector(
          onDoubleTap: widget.onPlay,
          child: AnimatedContainer(
            duration: VelaMotion.fast,
            height: 56,
            padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s3),
            decoration: BoxDecoration(
              color: selected
                  ? c.brandAmber.withValues(alpha: _hover ? 0.16 : 0.12)
                  : current
                      ? const Color(0x1FFFFFFF)
                      : (_hover ? const Color(0x0FFFFFFF) : Colors.transparent),
              border: Border.all(color: selected ? c.brandAmber.withValues(alpha: 0.35) : Colors.transparent),
              borderRadius: BorderRadius.circular(VelaRadius.control),
            ),
            child: Row(
              children: [
                ?widget.leading,
                SizedBox(
                  width: _numberWidth,
                  // Borítós sorban a lejátszás gomb a borítón jelenik meg; borító nélkül pontosan a
                  // sorszám helyén.
                  child: Center(
                    child: _hover && !current && !widget.showCover
                        ? GestureDetector(
                            behavior: HitTestBehavior.opaque,
                            onTap: widget.onPlay,
                            child: SizedBox.square(dimension: 32, child: Center(child: VelaSvgIcon(VelaIcons.play, size: 22, color: c.textPrimary))),
                          )
                        : current
                            ? PlayingBars(playing: playing)
                            : Text('${widget.number}', style: VelaTypography.mono.copyWith(fontSize: 16, fontWeight: FontWeight.w600, color: c.textSecondary)),
                  ),
                ),
                if (widget.showCover) ...[
                  _CoverPlay(
                    image: ref.watch(coverImageProvider((t.cover, 128))),
                    show: _hover && !current,
                    onPlay: widget.onPlay,
                  ),
                  const SizedBox(width: VelaSpace.s3),
                ],
                Expanded(
                  flex: 5,
                  child: Column(
                    mainAxisAlignment: MainAxisAlignment.center,
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Row(children: [
                        Flexible(child: Text(t.title, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: titleColor))),
                        if (t.explicit) ...[const SizedBox(width: VelaSpace.s2), const ExplicitMark(size: 14)],
                      ]),
                      Text(t.shownArtist, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.meta.copyWith(color: c.textSecondary)),
                    ],
                  ),
                ),
                if (widget.fileColumn)
                  Expanded(flex: 4, child: Text(trackFileLine(t), maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)))
                else if (widget.showAlbum)
                  Expanded(flex: 4, child: Text(t.albumTitle, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodySm.copyWith(color: c.textSecondary))),
                if (widget.showAnalysis) ...[
                  SizedBox(width: _bpmWidth, child: Align(alignment: Alignment.centerLeft, child: _bpmChip(t, c))),
                  SizedBox(width: _keyWidth, child: Align(alignment: Alignment.centerLeft, child: _keyChip(t, c))),
                  SizedBox(width: _loudWidth, child: Align(alignment: Alignment.centerLeft, child: _loudChip(t, c))),
                ],
                SizedBox(
                  width: 110,
                  child: Row(children: [
                    Flexible(child: FormatTag(t.resolution, tone: toneOfServer(t.quality))),
                    if (t.mqa) ...[const SizedBox(width: VelaSpace.s1), const MqaTag()],
                  ]),
                ),
                SizedBox(
                  width: 56,
                  child: Text(formatDurationMs(t.durationMs), textAlign: TextAlign.right, style: VelaTypography.mono.copyWith(color: c.textSecondary)),
                ),
              ],
            ),
          ),
        ),
      ),
      ),
    ),
    ),
    ),
    );
  }
}

/// A sor kis borítója; az egér a sor fölött: a borító kicsit sötétül, rajta a lejátszás gomb.
class _CoverPlay extends StatelessWidget {
  const _CoverPlay({required this.image, required this.show, required this.onPlay});
  final ImageProvider? image;
  final bool show;
  final VoidCallback onPlay;

  @override
  Widget build(BuildContext context) => GestureDetector(
        onTap: show ? onPlay : null,
        child: SizedBox.square(
          dimension: 40,
          child: Stack(fit: StackFit.expand, children: [
            CoverBox(image: image, size: 40),
            AnimatedOpacity(
              opacity: show ? 1 : 0,
              duration: VelaMotion.fast,
              child: DecoratedBox(
                decoration: BoxDecoration(color: const Color(0x8C000000), borderRadius: BorderRadius.circular(VelaRadius.coverSmall)),
                child: const Center(child: VelaSvgIcon(VelaIcons.play, size: 16, color: Colors.white)),
              ),
            ),
          ]),
        ),
      );
}

/// A szám fájljának adatai: `DSF · 5,6 MHz · 1 bit`, `FLAC · 96 kHz · 24 bit`.
String trackFileLine(Track t) {
  final rate = t.sampleRate >= 1000000
      ? '${(t.sampleRate / 1e6).toStringAsFixed(1).replaceAll('.', ',')} MHz'
      : '${_trimmed(t.sampleRate / 1000)} kHz';
  return '${t.codecLabel} · $rate · ${t.dsd ? 1 : (t.bits ?? 16)} bit';
}

String _trimmed(double v) => v == v.roundToDouble() ? '${v.round()}' : v.toStringAsFixed(1).replaceAll('.', ',');

const double _bpmWidth = 92;
const double _keyWidth = 84;
const double _loudWidth = 104;

/// Egy kis címke a számlista elemzés-oszlopaiban (J2 stílus).
Widget _chip(String text, VelaColorScheme c, {Widget? lead}) => Container(
      padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 3),
      decoration: BoxDecoration(color: const Color(0xFF1A1A1F), borderRadius: BorderRadius.circular(VelaRadius.pill)),
      child: Row(mainAxisSize: MainAxisSize.min, children: [
        ?lead,
        Flexible(child: Text(text, maxLines: 1, overflow: TextOverflow.clip, softWrap: false, style: VelaTypography.mono.copyWith(fontSize: 11, color: c.textSecondary))),
      ]),
    );

Widget _missing(VelaColorScheme c) => Text('–', style: VelaTypography.mono.copyWith(color: c.textMuted));

Widget _bpmChip(Track t, VelaColorScheme c) => t.bpm == null ? _missing(c) : _chip('${t.bpm!.round()} BPM', c);

/// A hangnem csak a Camelot-kóddal („9B”, színesen); a hangnév a súgóban.
Widget _keyChip(Track t, VelaColorScheme c) {
  final cam = t.camelot;
  if (cam == null) return _missing(c);
  final name = t.keyName;
  final chip = Container(
    padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 3),
    decoration: BoxDecoration(color: const Color(0xFF1A1A1F), borderRadius: BorderRadius.circular(VelaRadius.pill)),
    child: Text(cam, style: VelaTypography.mono.copyWith(fontSize: 11, fontWeight: FontWeight.w700, color: camelotColor(cam))),
  );
  return name == null ? chip : Tooltip(message: name, child: chip);
}

Widget _loudChip(Track t, VelaColorScheme c) => t.loudness == null ? _missing(c) : _chip('${formatDb(t.loudness!)} dB', c);

/// Oszlopfejléc a dallistákhoz. Ha van [onSort], az oszlopfejre kattintva rendez.
class TrackHeader extends StatelessWidget {
  const TrackHeader({super.key, this.showCover = true, this.middle = 'Album', this.showAnalysis = true, this.sort, this.onSort, this.leading = 0});
  final bool showCover;
  final String? middle;
  final bool showAnalysis;
  final ColumnSort? sort;
  final ValueChanged<TrackColumn>? onSort;

  /// A sorok elején álló elem (pl. fogantyú) szélessége.
  final double leading;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    Widget label(String text, TrackColumn? column, {bool right = false}) {
      final active = column != null && sort?.column == column;
      final st = VelaTypography.labelCaps.copyWith(color: active ? c.textPrimary : c.textMuted);
      final arrow = active ? (sort!.descending ? ' ↓' : ' ↑') : '';
      final text0 = Text.rich(
        TextSpan(text: text.toUpperCase(), children: [if (arrow.isNotEmpty) TextSpan(text: arrow, style: st.copyWith(color: c.actionAccentText))]),
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
        textAlign: right ? TextAlign.right : TextAlign.left,
        style: st,
      );
      if (column == null || onSort == null) return text0;
      final state = active ? (sort!.descending ? 'csökkenő' : 'növekvő') : 'nincs rendezve';
      return Semantics(
        button: true,
        label: '$text szerinti rendezés, most: $state',
        child: MouseRegion(
          cursor: SystemMouseCursors.click,
          child: GestureDetector(behavior: HitTestBehavior.opaque, onTap: () => onSort!(column), child: text0),
        ),
      );
    }

    final middleColumn = middle == 'Album' ? TrackColumn.album : null;
    return Padding(
      padding: const EdgeInsets.fromLTRB(VelaSpace.s3, VelaSpace.s2, VelaSpace.s3, VelaSpace.s2),
      child: Row(children: [
        if (leading > 0) SizedBox(width: leading),
        SizedBox(width: _numberWidth, child: Center(child: label('#', null))),
        if (showCover) const SizedBox(width: 52),
        Expanded(flex: 5, child: Align(alignment: Alignment.centerLeft, child: label('Cím', TrackColumn.title))),
        if (middle != null) Expanded(flex: 4, child: Align(alignment: Alignment.centerLeft, child: label(middle!, middleColumn))),
        if (showAnalysis) ...[
          SizedBox(width: _bpmWidth, child: label('BPM', TrackColumn.bpm)),
          SizedBox(width: _keyWidth, child: label('Hangnem', TrackColumn.key)),
          SizedBox(width: _loudWidth, child: label('Hangosság', TrackColumn.loudness)),
        ],
        SizedBox(width: 110, child: label('Formátum', TrackColumn.format)),
        SizedBox(width: 56, child: label('Idő', TrackColumn.duration, right: true)),
      ]),
    );
  }
}

/// Fejléc és számsorok, kattintható oszlopfejekkel: a rendezés helyben történik, és a
/// lejátszás a látott sorrendet követi. [unsorted]: rendezés nélkül ezt mutatja a sorok helyett
/// (pl. húzással rendezhető lista, lemezenkénti tagolás).
class SortableTracks extends StatefulWidget {
  const SortableTracks({
    super.key,
    required this.tracks,
    required this.onPlay,
    this.showCover = true,
    this.middle = 'Album',
    this.fileColumn = false,
    this.number,
    this.menu,
    this.unsorted,
    this.leading = 0,
  });

  final List<Track> tracks;

  /// Lejátszás: a számok a látott sorrendben, a [start]-tól.
  final void Function(List<Track> ordered, int start) onPlay;
  final bool showCover;
  final String? middle;
  final bool fileColumn;

  /// A sor száma (alapból az eredeti helye + 1).
  final int Function(Track t, int index)? number;

  /// A jobb klikkes menü az eredeti index szerint.
  final MenuTarget Function(int index, VoidCallback play)? menu;
  final Widget? unsorted;
  final double leading;

  @override
  State<SortableTracks> createState() => _SortableTracksState();
}

class _SortableTracksState extends State<SortableTracks> {
  ColumnSort? _sort;

  @override
  Widget build(BuildContext context) {
    final order = sortedOrder(widget.tracks, _sort);
    final ordered = [for (final i in order) widget.tracks[i]];
    return Column(children: [
      TrackHeader(
        showCover: widget.showCover,
        middle: widget.middle,
        sort: _sort,
        leading: _sort == null ? widget.leading : 0,
        onSort: (col) => setState(() => _sort = ColumnSort.next(_sort, col)),
      ),
      if (_sort == null && widget.unsorted != null)
        widget.unsorted!
      else
        for (final (pos, i) in order.indexed)
          Builder(builder: (context) {
            final t = widget.tracks[i];
            void play() => widget.onPlay(ordered, pos);
            return TrackRow(
              key: ValueKey(('sor', t.id, i)),
              track: t,
              number: widget.number?.call(t, i) ?? i + 1,
              showCover: widget.showCover,
              fileColumn: widget.fileColumn,
              onPlay: play,
              menu: widget.menu == null ? null : () => widget.menu!(i, play),
            );
          }),
    ]);
  }
}

/// Hiba a betöltéskor, újrapróbálással.
class LoadError extends StatelessWidget {
  const LoadError({super.key, required this.error, required this.onRetry});
  final Object error;
  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final network = error is ApiException && (error as ApiException).isNetwork;
    return Center(
      child: Padding(
        padding: const EdgeInsets.all(40),
        child: Column(mainAxisSize: MainAxisSize.min, children: [
          VelaSvgIcon(network ? VelaIcons.wifiOff : VelaIcons.warning, size: 36, color: c.textMuted),
          const SizedBox(height: VelaSpace.s4),
          Text(network ? 'A szerver nem érhető el.' : 'Nem sikerült betölteni.', style: VelaTypography.titleSm.copyWith(color: c.textPrimary)),
          const SizedBox(height: VelaSpace.s1),
          Text('$error', textAlign: TextAlign.center, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
          const SizedBox(height: VelaSpace.s4),
          OutlinedButton(
            onPressed: onRetry,
            style: OutlinedButton.styleFrom(foregroundColor: c.textPrimary, side: BorderSide(color: c.borderDefault), shape: const StadiumBorder()),
            child: const Text('Újra'),
          ),
        ]),
      ),
    );
  }
}

/// Csillogó vázlat betöltés közben (11-es animáció).
class Shimmer extends StatefulWidget {
  const Shimmer({super.key, required this.child});
  final Widget child;

  @override
  State<Shimmer> createState() => _ShimmerState();
}

class _ShimmerState extends State<Shimmer> with SingleTickerProviderStateMixin {
  late final _c = AnimationController(vsync: this, duration: const Duration(milliseconds: 1400));

  @override
  void initState() {
    super.initState();
    if (!WidgetsBinding.instance.platformDispatcher.accessibilityFeatures.disableAnimations) _c.repeat();
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => AnimatedBuilder(
        animation: _c,
        builder: (context, child) => ShaderMask(
          blendMode: BlendMode.srcATop,
          shaderCallback: (rect) => LinearGradient(
            begin: Alignment(-1 + 3 * _c.value - 1, 0),
            end: Alignment(-1 + 3 * _c.value, 0),
            colors: const [Color(0x00FFFFFF), Color(0x14FFFFFF), Color(0x00FFFFFF)],
          ).createShader(rect),
          child: child,
        ),
        child: widget.child,
      );
}

/// Egy vázlatdoboz.
class SkeletonBox extends StatelessWidget {
  const SkeletonBox({super.key, this.width, this.height = 14, this.radius = 6});
  final double? width;
  final double height;
  final double radius;

  @override
  Widget build(BuildContext context) => Container(
        width: width,
        height: height,
        decoration: BoxDecoration(color: const Color(0x14FFFFFF), borderRadius: BorderRadius.circular(radius)),
      );
}

/// A sor lejátszása „innen”: a lejátszó vezérlőjét adja vissza.
PlayerController playerOf(WidgetRef ref) => ref.read(playerProvider.notifier);

/// „Rendezés: Név szerint ▾” – a választható rendezések menüje.
class SortMenu<T> extends StatelessWidget {
  const SortMenu({super.key, required this.values, required this.selected, required this.label, required this.onSelected});
  final List<T> values;
  final T selected;
  final String Function(T) label;
  final ValueChanged<T> onSelected;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return MenuAnchor(
      style: velaMenuStyle(context),
      menuChildren: [
        for (final v in values)
          MenuItemButton(
            style: velaMenuItemStyle(context),
            leadingIcon: SizedBox(width: 16, child: v == selected ? VelaSvgIcon(VelaIcons.check, size: 14, color: c.actionAccent) : null),
            onPressed: () => onSelected(v),
            child: Text(label(v)),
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
          Text(label(selected), style: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w600)),
          const SizedBox(width: VelaSpace.s2),
          VelaSvgIcon(VelaIcons.chevronDown, size: 14, color: c.textSecondary),
        ]),
      ),
    );
  }
}
