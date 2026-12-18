import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart' show AlbumVersion, Track, Video, VideoChapter;
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

import '../library/track_menu.dart' show velaMenuItemStyle, velaMenuStyle;
import '../library/videos_page.dart' show VideoFrame, videoTime;
import '../library/widgets.dart' show versionLabel;
import '../lyrics/lyrics_page.dart';
import '../now_playing/signal_popup.dart';
import 'automix_pill.dart';
import 'connect_pill.dart';
import 'hover_card.dart';
import 'nav.dart';
import 'output_picker.dart';
import 'queue_panel.dart';

/// A lejátszósáv (P2): a szóló szám, vezérlők, folyamatjelző, minőség és jelút.
class PlayerBar extends ConsumerWidget {
  const PlayerBar({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final item = ref.watch(playerProvider.select((s) => s.current));
    // Borítófény: a sáv bal fele a borító színét kapja, jobbra a sötét üvegbe olvad.
    final glow = item == null ? null : ref.watch(queueItemColorProvider(item));
    return GlassPanel(
      radius: 20,
      padding: EdgeInsets.zero,
      child: DecoratedBox(
        decoration: BoxDecoration(
          gradient: glow == null
              ? null
              : LinearGradient(
                  colors: [glow.withValues(alpha: 0.42), glow.withValues(alpha: 0.10), Colors.transparent],
                  stops: const [0, 0.38, 0.75],
                ),
        ),
        child: Column(mainAxisSize: MainAxisSize.min, children: [
          if (item?.video case final v?) _VideoSeek(video: v) else if (item != null) const _EdgeSeek(),
          Padding(
            padding: EdgeInsets.fromLTRB(VelaSpace.s4, item == null ? VelaSpace.s2 : 0, VelaSpace.s4, VelaSpace.s2),
            child: SizedBox(height: 72, child: item == null ? const _Idle() : _Playing(item: item)),
          ),
        ]),
      ),
    );
  }
}

class _Idle extends StatelessWidget {
  const _Idle();

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Row(children: [
      CoverBox(image: null, size: 48),
      const SizedBox(width: VelaSpace.s3),
      Expanded(child: Text('Válassz egy albumot vagy dalt a lejátszáshoz.', style: VelaTypography.bodySm.copyWith(color: c.textMuted))),
      const ConnectPill(),
    ]);
  }
}

class _Playing extends ConsumerWidget {
  const _Playing({required this.item});
  final QueueItem item;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final view = ref.watch(trackViewProvider(item));
    final s = ref.watch(playerProvider);
    final player = ref.read(playerProvider.notifier);
    // Videónál is a Most szól nyílik: ott a kép.
    final video = item.video;
    final openNow = ref.read(nowPlayingOpenProvider.notifier).open;
    final track = item.isVideo ? null : item.track;
    final favs = ref.watch(favoritesProvider).value;
    final fav = track != null && (favs?.tracks.contains(track.id) ?? false);

    final source = s.source ?? view.format;
    final (chip, tone) = source != null
        ? (shortResolution(source), toneOf(source))
        : view.chips.isNotEmpty
            ? view.chips.first
            : ('', TagTone.neutral);
    final verdict = s.verdict;
    final (dot, verdictText) = switch ((s.outputError, verdict)) {
      (final String _, _) => (c.statusWarning, 'Kimeneti hiba'),
      (null, final PathVerdict v) => (v.bitPerfect ? c.statusSuccess : c.statusWarning, v.chipText),
      _ => (c.textMuted, s.playing && s.remote == null ? 'Megnyitás…' : ''),
    };

    // Széles (kinagyított) ablakban a két szél is szélesebb, hogy kevesebb szöveg vágódjon le.
    return LayoutBuilder(builder: (context, box) {
      final side = (box.maxWidth * 0.22).clamp(300.0, 440.0);
      return Row(
      children: [
        // Balra: a szám (kattintásra a Most szól).
        SizedBox(
          width: side,
          child: Row(children: [
            Semantics(
              button: true,
              label: video != null ? 'A videó megnyitása' : 'Most szól megnyitása',
              child: GestureDetector(
                onTap: openNow,
                child: MouseRegion(cursor: SystemMouseCursors.click, child: CoverBox(image: view.cover, size: 52)),
              ),
            ),
            const SizedBox(width: VelaSpace.s3),
            Expanded(
              child: GestureDetector(
                onTap: openNow,
                child: MouseRegion(
                  cursor: SystemMouseCursors.click,
                  child: Column(
                    mainAxisAlignment: MainAxisAlignment.center,
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Row(children: [
                        Flexible(child: Text(view.title, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary))),
                        if (view.explicit) ...[const SizedBox(width: VelaSpace.s2), const ExplicitMark(size: 14)],
                      ]),
                      if (track != null)
                        _ArtistAlbum(track: track)
                      else if (view.artist != null)
                        Text(view.artist!, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.meta.copyWith(color: c.textSecondary)),
                    ],
                  ),
                ),
              ),
            ),
            if (track != null)
              VelaIconButton.heart(
                filled: fav,
                label: fav ? 'Eltávolítás a kedvencek közül' : 'Kedvencekhez',
                size: 36,
                iconSize: 18,
                onPressed: () => ref.read(favoritesProvider.notifier).toggleTrack(track.id).catchError((Object _) {}),
              ),
          ]),
        ),
        const SizedBox(width: VelaSpace.s4),
        // Középen: vezérlők és idősáv. A Center kell: az Expanded szoros korlátja mellett a
        // maxWidth nem hatna, és kinagyítva az idősáv az egész képernyőn átnyúlna.
        Expanded(
          child: Center(
            child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 720),
            child: Column(
              mainAxisAlignment: MainAxisAlignment.center,
              children: [
                Row(
                  mainAxisAlignment: MainAxisAlignment.center,
                  children: [
                    _Time(s.position),
                    const SizedBox(width: VelaSpace.s3),
                    VelaIconButton(
                      icon: VelaIcons.shuffle,
                      label: s.shuffle ? 'Keverés kikapcsolása' : 'Keverés',
                      size: 34,
                      iconSize: 17,
                      active: s.shuffle,
                      onPressed: () => player.setShuffle(!s.shuffle),
                    ),
                    const SizedBox(width: VelaSpace.s2),
                    VelaIconButton(icon: VelaIcons.previous, label: 'Előző', size: 36, iconSize: 18, onPressed: player.previous),
                    const SizedBox(width: VelaSpace.s2),
                    VelaPlayButton(playing: s.playing, size: 40, loading: s.loading, onPressed: player.togglePlay),
                    const SizedBox(width: VelaSpace.s2),
                    VelaIconButton(icon: VelaIcons.next, label: 'Következő', size: 36, iconSize: 18, onPressed: player.next),
                    const SizedBox(width: VelaSpace.s2),
                    const VelaIconButton(icon: VelaIcons.repeat, label: 'Ismétlés – hamarosan', size: 34, iconSize: 17),
                    const SizedBox(width: VelaSpace.s3),
                    _Time(s.duration ?? view.duration),
                    const SizedBox(width: VelaSpace.s4),
                    const AutomixPill(),
                  ],
                ),
              ],
            ),
          ),
          ),
        ),
        const SizedBox(width: VelaSpace.s4),
        // Jobbra: minőség, jelút, eszköz, sor (távvezérléskor a szóló eszköz neve is).
        SizedBox(
          width: s.remote == null ? side + 150 : side + 60,
          child: Row(
            mainAxisAlignment: MainAxisAlignment.end,
            children: [
              Flexible(
                child: Container(
                  padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s2, vertical: 4),
                  decoration: BoxDecoration(
                    color: Colors.black.withValues(alpha: 0.28),
                    borderRadius: BorderRadius.circular(12),
                    border: Border.all(color: c.borderSubtle),
                  ),
                  child: Row(mainAxisSize: MainAxisSize.min, children: [
                    if (chip.isNotEmpty) item.isVideo ? FormatTag(chip, tone: tone) : VersionChip(child: FormatTag(chip, tone: tone)),
                    if (view.chips.any((c) => c.$2 == TagTone.mqa)) ...[const SizedBox(width: VelaSpace.s2), const MqaTag()],
                    if (verdictText.isNotEmpty || s.remote?.format != null) ...[
                      const SizedBox(width: VelaSpace.s2),
                      const Flexible(child: VerdictChip()),
                    ],
                    if (s.remote == null) ...[
                      const SizedBox(width: VelaSpace.s1),
                      const Flexible(child: _OutputButton()),
                      const VolumeControl(width: 80),
                    ],
                  ]),
                ),
              ),
              const SizedBox(width: VelaSpace.s2),
              const ConnectPill(),
              const SizedBox(width: VelaSpace.s1),
              VelaIconButton(
                icon: VelaIcons.lyrics,
                label: 'Dalszöveg',
                size: 36,
                iconSize: 18,
                active: ref.watch(navProvider.select((n) => n.current is LyricsDest)) && !ref.watch(nowPlayingOpenProvider),
                onPressed: () => toggleLyrics(ref),
              ),
              TapRegion(
                groupId: queueTapGroup,
                child: VelaIconButton(
                  icon: VelaIcons.queue,
                  label: 'Lejátszási sor',
                  size: 36,
                  iconSize: 18,
                  active: ref.watch(queuePanelOpenProvider),
                  onPressed: ref.read(queuePanelOpenProvider.notifier).toggle,
                ),
              ),
            ],
          ),
        ),
      ],
    );
    });
  }

  static TagTone toneOf(SourceFormat f) => switch (qualityOf(f)) {
        Quality.hiRes => TagTone.hiRes,
        Quality.dsd => TagTone.dsd,
        Quality.cd => TagTone.cd,
        Quality.lossy => TagTone.lossy,
      };
}

/// A lejátszósáv formátumcímkéje kattintható: a most szóló szám verziói (összevont albumnál),
/// és választásra ugyanonnan folytatódik a másik verzióból.
/// „Előadó · album” a cím alatt: rámutatva aláhúzás és kártya, kattintásra az oldaluk.
class _ArtistAlbum extends ConsumerWidget {
  const _ArtistAlbum({required this.track});
  final Track track;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final style = VelaTypography.meta.copyWith(color: c.textSecondary);
    final artist = track.shownArtist;
    final artistId = track.artistId;
    void go(Dest d) {
      ref.read(nowPlayingOpenProvider.notifier).close();
      ref.read(navProvider.notifier).go(d);
    }

    return Row(children: [
      if (artist.isNotEmpty)
        Flexible(
          child: artistId == null
              ? Text(artist, maxLines: 1, overflow: TextOverflow.ellipsis, style: style)
              : HoverLink(text: artist, style: style, card: () => ArtistHoverCard(artistId: artistId, name: artist), onTap: () => go(ArtistDest(artistId))),
        ),
      if (track.albumTitle.isNotEmpty) ...[
        if (artist.isNotEmpty) Text(' · ', style: style),
        Flexible(
          child: HoverLink(
            text: track.albumTitle,
            style: style,
            card: () => AlbumHoverCard(albumId: track.albumId, title: track.albumTitle, currentTrackId: track.id),
            onTap: () => go(AlbumDest(track.albumId)),
          ),
        ),
      ],
    ]);
  }
}

class VersionChip extends ConsumerStatefulWidget {
  const VersionChip({super.key, required this.child});
  final Widget child;

  @override
  ConsumerState<VersionChip> createState() => _VersionChipState();
}

class _VersionChipState extends ConsumerState<VersionChip> {
  final _menu = MenuController();
  bool _open = false;

  Future<void> _choose(int albumId, AlbumVersion v) async {
    final current = ref.read(playerProvider).current?.track;
    if (current == null) return;
    final detail = await ref.read(albumDetailProvider((albumId, v.id)).future);
    final i = matchingTrackIndex(detail.tracks, current);
    if (i == null) {
      ref.read(toastProvider.notifier).show('Ebben a verzióban nincs meg ez a szám', tone: ToastTone.error);
      return;
    }
    ref.read(playerProvider.notifier).swapCurrent(detail.tracks[i]);
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final track = ref.watch(playerProvider.select((s) => s.current?.track));
    if (track == null) return widget.child;
    final style = velaMenuItemStyle(context);
    // A verziókat csak a menü megnyitásakor kéri le.
    final detail = _open ? ref.watch(albumDetailProvider((track.albumId, null))) : null;
    final versions = detail?.value?.versions ?? const <AlbumVersion>[];
    return MenuAnchor(
      controller: _menu,
      style: velaMenuStyle(context),
      onOpen: () => setState(() => _open = true),
      onClose: () => setState(() => _open = false),
      menuChildren: [
        Padding(
          padding: const EdgeInsets.fromLTRB(10, 6, 10, 4),
          child: Text('VERZIÓ', style: VelaTypography.labelCaps.copyWith(color: c.textMuted)),
        ),
        if (detail == null || detail.isLoading)
          MenuItemButton(style: style, child: const Text('Betöltés…'))
        else if (versions.length < 2)
          MenuItemButton(style: style, child: const Text('Ennek az albumnak egy verziója van'))
        else
          for (final v in versions)
            MenuItemButton(
              style: style,
              leadingIcon: SizedBox(width: 16, child: v.id == track.versionId ? VelaSvgIcon(VelaIcons.check, size: 14, color: c.actionAccent) : null),
              onPressed: v.id == track.versionId ? null : () => _choose(track.albumId, v),
              child: Text(versionLabel(v, long: true)),
            ),
      ],
      child: Tooltip(
        message: 'Verzió választása',
        child: MouseRegion(
          cursor: SystemMouseCursors.click,
          child: GestureDetector(onTap: () => _menu.isOpen ? _menu.close() : _menu.open(), child: widget.child),
        ),
      ),
    );
  }
}

/// Idő a vezérlők két oldalán (a szám eleje / hossza).
class _Time extends StatelessWidget {
  const _Time(this.value);
  final Duration? value;

  @override
  Widget build(BuildContext context) => SizedBox(
        // Órás hossznál (koncertvideó) szélesebb, hogy ne törjön két sorba.
        width: (value?.inHours ?? 0) > 0 ? 54 : 40,
        child: Text(value == null ? '–:––' : formatTime(value!),
            maxLines: 1,
            softWrap: false,
            textAlign: TextAlign.center, style: VelaTypography.mono.copyWith(fontSize: 11.5, color: context.vela.textMuted)),
      );
}

/// Az idősáv a sáv felső élén: vékony, rámutatva vastagabb; kattintásra vagy húzásra teker.
/// Videónál az egyetlen idősáv: a lejátszósáv tetején, számonként (fejezetenként) felosztva,
/// fölötte a T3 buborékkal (képkocka, a szám neve, idő). A Videó oldalán nincs külön sáv.
class _VideoSeek extends ConsumerWidget {
  const _VideoSeek({required this.video});
  final Video video;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final (pos, dur) = ref.watch(playerProvider.select((s) => (s.position, s.duration)));
    final details = ref.watch(videoDetailsProvider(video.id)).value;
    final chapters = details?.chapters ?? const <VideoChapter>[];
    final total = dur ?? video.duration;
    return Padding(
      padding: const EdgeInsets.fromLTRB(VelaSpace.s4, 0, VelaSpace.s4, 0),
      child: VelaChapterSeekBar(
        position: pos,
        duration: total,
        starts: [for (final ch in chapters) ch.start],
        showTimes: false,
        onSeek: ref.read(playerProvider.notifier).seek,
        preview: (at) {
          final i = details?.chapterAt(at) ?? -1;
          return VelaSeekPreview(
            image: VideoFrame(videoId: video.id, at: at, fallback: video.poster),
            label: '${i >= 0 ? '${chapters[i].title} · ' : ''}${videoTime(at)}',
          );
        },
      ),
    );
  }
}

class _EdgeSeek extends ConsumerStatefulWidget {
  const _EdgeSeek();

  @override
  ConsumerState<_EdgeSeek> createState() => _EdgeSeekState();
}

class _EdgeSeekState extends ConsumerState<_EdgeSeek> {
  bool _hover = false;
  double? _drag;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final (pos, dur) = ref.watch(playerProvider.select((s) => (s.position, s.duration)));
    // Az Automix átúszása borostyánnal (átúszás közben erősebben), mint a Most szól idősávján.
    final automix = ref.watch(automixSettingsProvider.select((a) => a.on)) ? automixHighlight(ref.watch(playerProvider)) : null;
    final total = dur?.inMilliseconds ?? 0;
    final frac = _drag ?? (total > 0 ? (pos.inMilliseconds / total).clamp(0.0, 1.0) : 0.0);
    void seekTo(double x, double width) {
      if (total <= 0 || width <= 0) return;
      ref.read(playerProvider.notifier).seek(Duration(milliseconds: ((x / width).clamp(0.0, 1.0) * total).round()));
    }

    return LayoutBuilder(builder: (context, box) {
      final w = box.maxWidth;
      return Semantics(
        slider: true,
        label: 'Idősáv',
        value: '${formatTime(pos)} / ${dur == null ? '–' : formatTime(dur)}',
        child: MouseRegion(
          cursor: total > 0 ? SystemMouseCursors.click : MouseCursor.defer,
          onEnter: (_) => setState(() => _hover = true),
          onExit: (_) => setState(() => _hover = false),
          child: GestureDetector(
            behavior: HitTestBehavior.opaque,
            onTapUp: (d) => seekTo(d.localPosition.dx, w),
            onHorizontalDragUpdate: (d) => setState(() => _drag = (d.localPosition.dx / w).clamp(0.0, 1.0)),
            onHorizontalDragEnd: (_) {
              if (_drag != null) seekTo(_drag! * w, w);
              setState(() => _drag = null);
            },
            // A kattintható sáv magasabb a látható vonalnál, hogy elsőre eltalálható legyen.
            child: SizedBox(
              height: 16,
              child: Align(
                alignment: Alignment.topCenter,
                child: AnimatedContainer(
                  duration: const Duration(milliseconds: 120),
                  height: _hover || _drag != null ? 5 : 3,
                  color: c.textPrimary.withValues(alpha: 0.10),
                  child: Stack(fit: StackFit.expand, children: [
                    if (automix case ((final a, final b), final strong))
                      FractionallySizedBox(
                        alignment: Alignment.centerLeft,
                        widthFactor: b.clamp(0.0, 1.0),
                        child: Align(
                          alignment: Alignment.centerRight,
                          child: FractionallySizedBox(
                            widthFactor: b <= 0 ? 0 : ((b - a) / b).clamp(0.0, 1.0),
                            child: ColoredBox(color: c.brandAmber.withValues(alpha: strong ? 0.7 : 0.35)),
                          ),
                        ),
                      ),
                    FractionallySizedBox(
                      alignment: Alignment.centerLeft,
                      widthFactor: frac,
                      child: DecoratedBox(
                        decoration: BoxDecoration(gradient: LinearGradient(colors: [c.actionAccent, c.textPrimary])),
                      ),
                    ),
                  ]),
                ),
              ),
            ),
          ),
        ),
      );
    });
  }
}

/// A kimenetválasztó gomb a sávon: DAC-ikon (felismert DAC-nál aranyszínű), név, nyíl.
class _OutputButton extends ConsumerWidget {
  const _OutputButton();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final dac = outputIsDac(ref);
    final name = outputName(ref);
    return OutputMenu(
      builder: (context, controller) => Tooltip(
        message: 'Kimeneti eszköz',
        child: InkWell(
          borderRadius: BorderRadius.circular(999),
          onTap: () => controller.isOpen ? controller.close() : controller.open(),
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s2, vertical: 5),
            child: Row(mainAxisSize: MainAxisSize.min, children: [
              VelaSvgIcon(VelaIcons.dac, size: 15, color: dac ? c.qualityHires : c.textSecondary),
              const SizedBox(width: 6),
              Flexible(
                child: Text(name, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.meta.copyWith(color: c.textPrimary)),
              ),
              const SizedBox(width: 2),
              VelaSvgIcon(VelaIcons.chevronDown, size: 13, color: c.textMuted),
            ]),
          ),
        ),
      ),
    );
  }
}
