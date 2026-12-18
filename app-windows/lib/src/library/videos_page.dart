/// Videók (L3, W1): a lista fent a legutóbbi koncerttel, alatta szűrhető rács (Mind, Klipek, Koncertek); a
/// lejátszó ablakban (videó, alatta a cím és a címkék, jobbra a számok bélyegképekkel), T3
/// idősávval; F vagy dupla kattintás: teljes képernyő. A hangot a Vela-motor adja (a videó
/// kivont hangsávja), a kép némítva fut és ahhoz igazodik.
library;

import 'dart:async';
import 'dart:io';
import 'dart:math' as math;

import 'package:file_selector/file_selector.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:http/http.dart' as http;
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';
import 'package:media_kit_video/media_kit_video.dart' as mk;

import '../shell/fullscreen.dart';
import '../shell/nav.dart';
import 'mpv_video.dart';
import 'widgets.dart';

/// A videó rövid adatai a kártyán: `1080p`, `4K HDR`.
String videoBadge(Video v) => [?v.resolution, if (v.hdr != null) 'HDR'].join(' ');

/// Idő órával, ha kell: `1:21:02`, `4:12`.
String videoTime(Duration d) {
  final h = d.inHours, m = d.inMinutes % 60, s = (d.inSeconds % 60).toString().padLeft(2, '0');
  return h > 0 ? '$h:${m.toString().padLeft(2, '0')}:$s' : '$m:$s';
}

/// Előnézeti képkocka a szerverről (a tokennel).
class VideoFrame extends ConsumerWidget {
  const VideoFrame({super.key, required this.videoId, required this.at, this.fallback});
  final int videoId;
  final Duration at;
  final String? fallback;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final session = ref.watch(sessionProvider).value;
    if (session is! LoggedIn) return const ColoredBox(color: Color(0xFF111114));
    final c = session.client;
    final poster = fallback == null ? null : ref.watch(coverImageProvider((fallback, 512)));
    Widget still() => poster == null ? const ColoredBox(color: Color(0xFF111114)) : Image(image: poster, fit: BoxFit.cover);
    return Image.network(
      c.videoFrameUri(videoId, at.inMilliseconds).toString(),
      headers: c.authHeaders,
      fit: BoxFit.cover,
      gaplessPlayback: true,
      errorBuilder: (_, _, _) => still(),
      frameBuilder: (_, child, frame, sync) => frame == null && !sync ? still() : child,
    );
  }
}

/// Egy videó posztere 16:9-ben, a hosszal és a felbontással.
class VideoPoster extends ConsumerWidget {
  const VideoPoster({super.key, required this.video, required this.width, this.radius = 10});
  final Video video;
  final double width;
  final double radius;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final image = ref.watch(coverImageProvider((video.poster, width > 300 ? 1024 : 512)));
    final badge = videoBadge(video);
    Widget tag(String text, {Color? color}) => Container(
          padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
          decoration: BoxDecoration(color: const Color(0x99000000), borderRadius: BorderRadius.circular(4)),
          child: Text(text, style: VelaTypography.mono.copyWith(fontSize: 10.5, color: color ?? Colors.white)),
        );
    return ClipRRect(
      borderRadius: BorderRadius.circular(radius),
      child: SizedBox(
        width: width,
        height: width * 9 / 16,
        child: Stack(fit: StackFit.expand, children: [
          image == null
              ? DecoratedBox(
                  decoration: BoxDecoration(gradient: LinearGradient(colors: [c.brandViolet.withValues(alpha: 0.35), const Color(0xFF111114)])),
                  child: Center(child: VelaSvgIcon(VelaIcons.monitor, size: 28, color: c.textMuted)),
                )
              : Image(image: image, fit: BoxFit.cover),
          if (badge.isNotEmpty) Positioned(left: 6, top: 6, child: tag(badge, color: video.hdr != null ? c.brandAmber : null)),
          Positioned(right: 6, bottom: 6, child: tag(videoTime(video.duration))),
        ]),
      ),
    );
  }
}

/// A Videók oldal (L3).
class VideosPage extends ConsumerWidget {
  const VideosPage({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final async = ref.watch(videosProvider);
    return switch (async) {
      AsyncData(:final value) when value.isEmpty => ListView(children: [
          const PageTitle('Videók'),
          const SizedBox(height: VelaSpace.s6),
          Text('Még nincs videó.', style: VelaTypography.title.copyWith(color: c.textPrimary)),
          const SizedBox(height: VelaSpace.s2),
          Text('Videómappát a webes adminban lehet hozzáadni (Videók → Mappák); a klipek és a koncertfelvételek utána itt jelennek meg.',
              style: VelaTypography.body.copyWith(color: c.textSecondary)),
        ]),
      AsyncData(:final value) => _List(videos: value),
      AsyncError(:final error) => LoadError(error: error, onRetry: () => ref.invalidate(videosProvider)),
      _ => const Center(child: SizedBox.square(dimension: 22, child: CircularProgressIndicator(strokeWidth: 2))),
    };
  }
}

class _List extends ConsumerWidget {
  const _List({required this.videos});
  final List<Video> videos;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final concerts = [for (final v in videos) if (v.isConcert) v]..sort((a, b) => b.id.compareTo(a.id));
    final featured = concerts.firstOrNull ?? ([...videos]..sort((a, b) => b.id.compareTo(a.id))).first;
    final image = ref.watch(coverImageProvider((featured.poster, 1024)));
    final nav = ref.read(navProvider.notifier);

    final kicker = [
      featured.isConcert ? 'KONCERT' : 'KLIP',
      if (featured.chapterCount > 0) '${featured.chapterCount} SZÁM',
      ?featured.resolution,
    ].join(' · ');

    return ListView(padding: const EdgeInsets.only(bottom: VelaSpace.s8), children: [
      // Kiemelt: a legutóbbi koncert, a poszterével.
      ClipRRect(
        borderRadius: BorderRadius.circular(VelaRadius.panel),
        child: SizedBox(
          height: 380,
          child: Stack(fit: StackFit.expand, children: [
            if (image != null) Image(image: image, fit: BoxFit.cover, alignment: const Alignment(0, -0.3)) else ColoredBox(color: c.backgroundElevated),
            const DecoratedBox(
              decoration: BoxDecoration(
                gradient: LinearGradient(
                  begin: Alignment.topCenter,
                  end: Alignment.bottomCenter,
                  colors: [Color(0x66000000), Color(0x00000000), Color(0xE60A0A0C)],
                  stops: [0, 0.35, 1],
                ),
              ),
            ),
            Positioned(
              left: VelaSpace.s6,
              top: VelaSpace.s5,
              child: Text('Videók', style: VelaTypography.h2.copyWith(color: Colors.white, shadows: const [Shadow(blurRadius: 12)])),
            ),
            Positioned(
              left: VelaSpace.s6,
              right: VelaSpace.s6,
              bottom: VelaSpace.s6,
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(kicker, style: VelaTypography.labelCaps.copyWith(color: c.brandAmber, letterSpacing: 1)),
                const SizedBox(height: 4),
                Text(featured.title, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.h2.copyWith(color: Colors.white)),
                Text([?featured.artist, if (featured.year != null) '${featured.year}'].join(' · '), style: VelaTypography.bodyLg.copyWith(color: c.textSecondary)),
                const SizedBox(height: VelaSpace.s4),
                Row(children: [
                  FilledButton.icon(
                    onPressed: featured.audioReady ? () => playVideoNow(ref, featured) : null,
                    icon: const VelaSvgIcon(VelaIcons.play, size: 16, color: Color(0xFF0A0A0C)),
                    label: const Text('Lejátszás'),
                    style: FilledButton.styleFrom(backgroundColor: Colors.white, foregroundColor: const Color(0xFF0A0A0C), minimumSize: const Size(0, 42)),
                  ),
                  const SizedBox(width: VelaSpace.s3),
                  OutlinedButton.icon(
                    onPressed: () => nav.go(VideoDest(featured.id)),
                    icon: VelaSvgIcon(VelaIcons.list, size: 16, color: c.textPrimary),
                    label: Text(featured.isConcert ? 'Számok' : 'Részletek'),
                    style: OutlinedButton.styleFrom(
                      foregroundColor: c.textPrimary,
                      backgroundColor: const Color(0x1AFFFFFF),
                      side: const BorderSide(color: Color(0x33FFFFFF)),
                      minimumSize: const Size(0, 42),
                    ),
                  ),
                ]),
              ]),
            ),
          ]),
        ),
      ),
      const SizedBox(height: VelaSpace.s6),
      _Grid(videos: videos),
    ]);
  }
}

enum _Filter { all, clips, concerts }

/// Mind · Klipek · Koncertek szűrő, alatta a 16:9-es kártyák rácsa (a legújabb elöl).
class _Grid extends StatefulWidget {
  const _Grid({required this.videos});
  final List<Video> videos;

  @override
  State<_Grid> createState() => _GridState();
}

class _GridState extends State<_Grid> {
  _Filter _filter = _Filter.all;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final list = [
      for (final v in widget.videos)
        if (_filter == _Filter.all || (_filter == _Filter.concerts) == v.isConcert) v,
    ]..sort((a, b) => b.id.compareTo(a.id));
    final hasClips = widget.videos.any((v) => !v.isConcert);
    final hasConcerts = widget.videos.any((v) => v.isConcert);
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Row(children: [
        FilterChips<_Filter>(
          options: [
            (_Filter.all, 'Mind'),
            if (hasClips) (_Filter.clips, 'Klipek'),
            if (hasConcerts) (_Filter.concerts, 'Koncertek'),
          ],
          selected: _filter,
          onSelected: (f) => setState(() => _filter = f),
        ),
        const Spacer(),
        Text('Legújabb', style: VelaTypography.meta.copyWith(color: c.textSecondary)),
      ]),
      const SizedBox(height: VelaSpace.s5),
      LayoutBuilder(builder: (context, box) {
        const gap = VelaSpace.s5;
        final n = math.max(2, ((box.maxWidth + gap) / (260 + gap)).floor());
        final w = (box.maxWidth - gap * (n - 1)) / n;
        return Wrap(spacing: gap, runSpacing: VelaSpace.s6, children: [for (final v in list) VideoCard(video: v, width: w)]);
      }),
    ]);
  }
}

/// Videókártya: poszter, cím, előadó; kattintásra a lejátszó nyílik és indul.
class VideoCard extends ConsumerStatefulWidget {
  const VideoCard({super.key, required this.video, this.width = 240});
  final Video video;
  final double width;

  @override
  ConsumerState<VideoCard> createState() => _VideoCardState();
}

class _VideoCardState extends ConsumerState<VideoCard> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final v = widget.video;
    return Semantics(
      button: true,
      label: '${v.title}${v.artist == null ? '' : ', ${v.artist}'}',
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        onEnter: (_) => setState(() => _hover = true),
        onExit: (_) => setState(() => _hover = false),
        child: GestureDetector(
          onTap: () => v.audioReady ? playVideoNow(ref, v) : ref.read(navProvider.notifier).go(VideoDest(v.id)),
          child: SizedBox(
            width: widget.width,
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              AnimatedSlide(
                duration: VelaMotion.fast,
                offset: Offset(0, _hover ? -0.02 : 0),
                child: VideoPoster(video: v, width: widget.width),
              ),
              const SizedBox(height: VelaSpace.s2),
              Text(v.title, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodyLg.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
              Text([?v.artist, if (v.year != null) '${v.year}'].join(' · '),
                  maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
              Text(v.isConcert ? 'koncert${v.chapterCount > 0 ? ' · ${v.chapterCount} szám' : ''}' : 'klip',
                  style: VelaTypography.mono.copyWith(fontSize: 11, color: c.brandViolet)),
            ]),
          ),
        ),
      ),
    );
  }
}

/// A videó indítása: a kép a Most szól nézetben látszik (az ötletoldal szerint).
bool playVideoNow(WidgetRef ref, Video v, {Duration start = Duration.zero}) {
  final ok = ref.read(playerProvider.notifier).playVideo(v, start: start);
  if (ok) ref.read(nowPlayingOpenProvider.notifier).open();
  return ok;
}

/// Videó a Most szólban: nagyban a kép, bal felül a lekicsinyítés, jobbra a Következik ·
/// Számok · Közreműködők panel; az idősáv lent, a lejátszósávban.
class VideoNowPlaying extends ConsumerWidget {
  const VideoNowPlaying({super.key, required this.videoId});
  final int videoId;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final async = ref.watch(videoDetailsProvider(videoId));
    return ColoredBox(
      color: c.backgroundBase,
      child: Padding(
        padding: const EdgeInsets.fromLTRB(VelaSpace.s6, VelaSpace.s5, VelaSpace.s6, VelaSpace.s4),
        child: switch (async) {
          AsyncData(:final value) => _Player(key: ValueKey(('most', videoId)), details: value, autoplay: false, overlay: true),
          AsyncError(:final error) => LoadError(error: error, onRetry: () => ref.invalidate(videoDetailsProvider(videoId))),
          _ => const Center(child: SizedBox.square(dimension: 22, child: CircularProgressIndicator(strokeWidth: 2))),
        },
      ),
    );
  }
}

/// A videó adatlapja: poszter, adatok, számok; a lejátszás a Most szólban nyílik.
class VideoPage extends ConsumerWidget {
  const VideoPage({super.key, required this.dest});
  final VideoDest dest;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final async = ref.watch(videoDetailsProvider(dest.id));
    return switch (async) {
      AsyncData(:final value) => _Player(key: ValueKey(dest.id), details: value, autoplay: dest.autoplay),
      AsyncError(:final error) => LoadError(error: error, onRetry: () => ref.invalidate(videoDetailsProvider(dest.id))),
      _ => const Center(child: SizedBox.square(dimension: 22, child: CircularProgressIndicator(strokeWidth: 2))),
    };
  }
}

/// Miért nem látszik a kép.
enum _Picture { loading, ready, failed }

class _Player extends ConsumerStatefulWidget {
  const _Player({super.key, required this.details, required this.autoplay, this.overlay = false});
  final VideoDetails details;
  final bool autoplay;

  /// A Most szól rétegben fut (élő kép); különben adatlap (poszter, a lejátszás a Most szólt nyitja).
  final bool overlay;

  @override
  ConsumerState<_Player> createState() => _PlayerState();
}

class _PlayerState extends ConsumerState<_Player> {
  MpvVideo? _controller;
  VideoSync? _sync;
  _Picture _picture = _Picture.loading;
  final _focus = FocusNode();
  bool _hover = false;
  Timer? _hideTimer;
  double? _download;

  Video get _video => widget.details.video;
  List<VideoChapter> get _chapters => widget.details.chapters;

  @override
  void initState() {
    super.initState();
    if (widget.overlay) unawaited(_open());
    if (widget.autoplay) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted && ref.read(playerProvider).current?.video?.id != _video.id) _play();
      });
    }
  }

  Future<void> _open() async {
    final session = ref.read(sessionProvider).value;
    if (session is! LoggedIn) return;
    final MpvVideo video;
    try {
      video = await MpvVideo.open(session.client.videoFileUri(_video.id, container: _video.container), session.client.authHeaders);
    } catch (_) {
      if (mounted) setState(() => _picture = _Picture.failed);
      return;
    }
    if (!mounted) {
      await video.dispose();
      return;
    }
    setState(() {
      _controller = video;
      _picture = _Picture.ready;
      _sync = VideoSync(ref: ref, controller: video, videoId: _video.id);
    });
  }

  @override
  void dispose() {
    _hideTimer?.cancel();
    _sync?.dispose();
    unawaited(_controller?.dispose());
    _focus.dispose();
    super.dispose();
  }

  bool get _isMine => ref.read(playerProvider).current?.video?.id == _video.id;

  void _play([Duration start = Duration.zero]) {
    final ok = playVideoNow(ref, _video, start: start);
    if (!ok && mounted) {
      ref.read(toastProvider.notifier).show(
            _video.audioReady ? 'A videó most nem indítható' : 'A hangsáv még készül',
            detail: _video.audioReady ? 'Távvezérlés közben a videót ezen a gépen nem lehet elindítani.' : 'Pár perc múlva újra próbáld.',
          );
    }
  }

  void _toggle() {
    if (_isMine && !widget.overlay) {
      ref.read(nowPlayingOpenProvider.notifier).open();
    } else if (_isMine) {
      ref.read(playerProvider.notifier).togglePlay();
    } else {
      _play();
    }
  }

  void _seek(Duration to) {
    if (!_isMine) return _play(to);
    ref.read(playerProvider.notifier).seek(to);
    if (!widget.overlay) ref.read(nowPlayingOpenProvider.notifier).open();
  }

  void _chapterStep(int delta) {
    final s = ref.read(playerProvider);
    final i = widget.details.chapterAt(s.position);
    if (delta < 0 && i >= 0 && s.position - _chapters[i].start > const Duration(seconds: 3)) {
      _seek(_chapters[i].start);
      return;
    }
    final j = (i < 0 ? (delta > 0 ? 0 : -1) : i + delta);
    if (j >= 0 && j < _chapters.length) _seek(_chapters[j].start);
  }

  void _wake() {
    if (!_hover) setState(() => _hover = true);
    _hideTimer?.cancel();
    _hideTimer = Timer(const Duration(seconds: 3), () {
      if (mounted) setState(() => _hover = false);
    });
  }

  Future<void> _fullscreen() async {
    final controller = _controller;
    WindowFullscreen.set(true);
    await Navigator.of(context, rootNavigator: true).push(PageRouteBuilder<void>(
      opaque: true,
      transitionDuration: VelaMotion.base,
      pageBuilder: (_, _, _) => _Fullscreen(details: widget.details, controller: controller, picture: _picture, onSeek: _seek, onStep: _chapterStep, onToggle: _toggle),
      transitionsBuilder: (_, a, _, child) => FadeTransition(opacity: a, child: child),
    ));
    WindowFullscreen.set(false);
    if (mounted) _focus.requestFocus();
  }

  Future<void> _save() async {
    final session = ref.read(sessionProvider).value;
    if (session is! LoggedIn || _download != null) return;
    final ext = _video.container.contains('matroska') ? 'mkv' : (_video.container.split(',').first.trim().isEmpty ? 'mkv' : _video.container.split(',').first.trim());
    final name = '${[?_video.artist, _video.title].join(' - ')}.$ext'.replaceAll(RegExp(r'[\\/:*?"<>|]'), '_');
    final loc = await getSaveLocation(suggestedName: name);
    if (loc == null || !mounted) return;
    final toast = ref.read(toastProvider.notifier);
    setState(() => _download = 0);
    final client = http.Client();
    final part = File('${loc.path}.letoltes');
    try {
      final req = http.Request('GET', session.client.videoFileUri(_video.id))..headers.addAll(session.client.authHeaders);
      final res = await client.send(req);
      if (res.statusCode != 200) throw HttpException('HTTP ${res.statusCode}');
      final total = res.contentLength ?? _video.fileSize;
      final sink = part.openWrite();
      var got = 0;
      await for (final chunk in res.stream) {
        sink.add(chunk);
        got += chunk.length;
        if (mounted && total > 0) setState(() => _download = got / total);
      }
      await sink.close();
      await part.rename(loc.path);
      toast.show('A videó letöltve', detail: loc.path);
    } catch (e) {
      if (await part.exists()) await part.delete();
      toast.show('A letöltés nem sikerült', detail: '$e');
    } finally {
      client.close();
      if (mounted) setState(() => _download = null);
    }
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final v = _video;
    final s = ref.watch(playerProvider);
    final mine = s.current?.video?.id == v.id;
    final position = mine ? s.position : Duration.zero;
    final current = mine ? widget.details.chapterAt(position) : -1;
    final badges = <(String, TagTone)>[
      ([?v.resolution, v.dynamicRange].join(' · '), v.hdr != null ? TagTone.hiRes : TagTone.neutral),
      if (v.codecLabel != null) (v.codecLabel!, TagTone.neutral),
      if (v.audioLabel != null) (v.audioLabel!, (v.audioRate ?? 0) > 48000 || (v.audioBits ?? 16) > 16 ? TagTone.hiRes : TagTone.cd),
    ];
    final kicker = [v.isConcert ? 'KONCERT' : 'KLIP', if (v.artist != null) v.artist!.toUpperCase(), if (v.year != null) '${v.year}'].join(' · ');

    final surface = MouseRegion(
      onHover: (_) => _wake(),
      onExit: (_) => setState(() => _hover = false),
      child: ClipRRect(
          borderRadius: BorderRadius.circular(14),
          child: AspectRatio(
            aspectRatio: 16 / 9,
            child: Stack(fit: StackFit.expand, children: [
              _Surface(video: v, controller: _controller, picture: _picture, state: widget.details.audioState, error: widget.details.audioError),
              // A kattintásokat a gombok mögötti réteg kapja: a gombok nem várnak a dupla kattintásra.
              if (_picture == _Picture.ready || _picture == _Picture.loading)
                GestureDetector(behavior: HitTestBehavior.opaque, onTap: _toggle, onDoubleTap: widget.overlay ? _fullscreen : null),
              if (_picture == _Picture.ready || _picture == _Picture.loading)
                AnimatedOpacity(
                  duration: VelaMotion.base,
                  opacity: _hover || !s.playing || !mine ? 1 : 0,
                  child: _Controls(playing: mine && s.playing, loading: mine && s.loading, onToggle: _toggle, onStep: _chapters.isEmpty ? null : _chapterStep, onFullscreen: _fullscreen),
                ),
              // Bal felül a lekicsinyítés: vissza az előző oldalra, a hang a lejátszósávban szól tovább.
              if (widget.overlay)
                Positioned(
                  left: VelaSpace.s3,
                  top: VelaSpace.s3,
                  child: AnimatedOpacity(
                    duration: VelaMotion.base,
                    opacity: _hover || !s.playing ? 1 : 0,
                    child: _GlassButton(icon: VelaIcons.chevronDown, label: 'Lekicsinyítés', onPressed: ref.read(nowPlayingOpenProvider.notifier).close),
                  ),
                ),
            ]),
          ),
        ),
    );

    final info = Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
      Text(kicker, style: VelaTypography.labelCaps.copyWith(color: c.brandAmber, letterSpacing: 1)),
      const SizedBox(height: 4),
      Text(current >= 0 ? _chapters[current].title : v.title,
          maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.h2.copyWith(fontSize: 28, color: c.textPrimary)),
      if (current >= 0) Text('${current + 1}/${_chapters.length} · ${v.title}', style: VelaTypography.body.copyWith(color: c.textSecondary)),
      const SizedBox(height: VelaSpace.s3),
      Row(children: [
        Expanded(child: Wrap(spacing: 6, runSpacing: 6, children: [for (final (t, tone) in badges) FormatTag(t, tone: tone)])),
        _GlassButton(
          icon: VelaIcons.file,
          label: _download == null ? 'Letöltés' : 'Letöltés… ${(_download! * 100).round()}%',
          onPressed: _download == null ? _save : null,
        ),
      ]),
    ]);

    final timeline = VelaChapterSeekBar(
      position: position,
      duration: v.duration,
      starts: [for (final ch in _chapters) ch.start],
      onSeek: v.audioReady ? _seek : null,
      preview: (at) {
        final i = widget.details.chapterAt(at);
        return VelaSeekPreview(
          image: VideoFrame(videoId: v.id, at: at, fallback: v.poster),
          label: '${i >= 0 ? '${_chapters[i].title} · ' : ''}${videoTime(at)}',
        );
      },
    );

    return Focus(
      focusNode: _focus,
      autofocus: true,
      onKeyEvent: (_, e) {
        if (e is! KeyDownEvent) return KeyEventResult.ignored;
        if (FocusManager.instance.primaryFocus?.context?.findAncestorWidgetOfExactType<EditableText>() != null) return KeyEventResult.ignored;
        if (e.logicalKey == LogicalKeyboardKey.keyF) {
          _fullscreen();
          return KeyEventResult.handled;
        }
        if (e.logicalKey == LogicalKeyboardKey.space) {
          _toggle();
          return KeyEventResult.handled;
        }
        return KeyEventResult.ignored;
      },
      child: LayoutBuilder(builder: (context, box) {
        final side = box.maxWidth >= 980;
        final songs = _SongList(details: widget.details, current: current, onTap: (ch) => _seek(ch.start));
        final list = widget.overlay ? _SidePanel(details: widget.details, songs: songs) : songs;
        final main = ListView(padding: const EdgeInsets.only(bottom: VelaSpace.s6), children: [
          surface,
          // Az idősáv csak egy van: lent a lejátszósávban, számonként felosztva.
          if (!mine && !widget.overlay) ...[const SizedBox(height: VelaSpace.s4), timeline],
          const SizedBox(height: VelaSpace.s4),
          info,
          if (!side) ...[const SizedBox(height: VelaSpace.s6), SizedBox(height: 420, child: list)],
        ]);
        if (!side) return main;
        return Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Expanded(child: main),
          const SizedBox(width: VelaSpace.s5),
          SizedBox(width: widget.overlay ? 380 : 340, child: list),
        ]);
      }),
    );
  }
}

/// A kép, vagy ha nem látszik, az oka (a poszter előtt).
class _Surface extends ConsumerWidget {
  const _Surface({required this.video, required this.controller, required this.picture, required this.state, this.error});
  final Video video;
  final MpvVideo? controller;
  final _Picture picture;
  final String state;
  final String? error;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final poster = ref.watch(coverImageProvider((video.poster, 1024)));
    Widget message(String title, String text, {List<Widget> actions = const []}) => Stack(fit: StackFit.expand, children: [
          if (poster != null) Opacity(opacity: 0.25, child: Image(image: poster, fit: BoxFit.cover)),
          Center(
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 420),
              child: Column(mainAxisSize: MainAxisSize.min, children: [
                VelaSvgIcon(VelaIcons.warning, size: 28, color: c.statusWarning),
                const SizedBox(height: VelaSpace.s3),
                Text(title, textAlign: TextAlign.center, style: VelaTypography.bodyLg.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
                const SizedBox(height: 4),
                Text(text, textAlign: TextAlign.center, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
                if (actions.isNotEmpty) ...[const SizedBox(height: VelaSpace.s4), Wrap(spacing: 8, children: actions)],
              ]),
            ),
          ),
        ]);
    if (state == 'hiba') return message('A hangsáv nem vonható ki', error ?? 'A szerver nem tudta kivonni a videó hangját.');
    if (state != 'kesz') return message('A hangsáv még készül', 'A szerver kivonja a videó hangját a Vela-motornak. Pár perc, és indulhat.');
    return switch (picture) {
      _Picture.ready => ColoredBox(
          color: Colors.black,
          child: mk.Video(controller: controller!.view, controls: mk.NoVideoControls, wakelock: false),
        ),
      _Picture.failed => message('A kép nem játszható le ezen a gépen', 'A hang így is szól a Vela-motoron. A videó formátuma: ${video.codecLabel ?? '?'}, ${video.container}.'),
      _Picture.loading => Stack(fit: StackFit.expand, children: [
          ColoredBox(color: Colors.black, child: poster == null ? null : Image(image: poster, fit: BoxFit.cover)),
        ]),
    };
  }
}

/// A kép közepén: előző szám, lejátszás/szünet, következő szám; jobbra lent teljes képernyő.
class _Controls extends StatelessWidget {
  const _Controls({required this.playing, required this.loading, required this.onToggle, required this.onStep, required this.onFullscreen});
  final bool playing;
  final bool loading;
  final VoidCallback onToggle;
  final void Function(int)? onStep;
  final VoidCallback onFullscreen;

  @override
  Widget build(BuildContext context) {
    Widget round(VelaIcons icon, VoidCallback? onTap, String tip) => Tooltip(
          message: tip,
          child: Material(
            color: const Color(0x66000000),
            shape: const CircleBorder(),
            child: InkWell(
              customBorder: const CircleBorder(),
              onTap: onTap,
              child: SizedBox.square(dimension: 46, child: Center(child: VelaSvgIcon(icon, size: 22, color: onTap == null ? const Color(0x66FFFFFF) : Colors.white))),
            ),
          ),
        );
    return DecoratedBox(
      decoration: const BoxDecoration(
        gradient: LinearGradient(
          begin: Alignment.topCenter,
          end: Alignment.bottomCenter,
          colors: [Color(0x55000000), Color(0x00000000), Color(0x00000000), Color(0x88000000)],
          stops: [0, 0.3, 0.6, 1],
        ),
      ),
      child: Stack(children: [
        Center(
          child: Row(mainAxisSize: MainAxisSize.min, children: [
            round(VelaIcons.previous, onStep == null ? null : () => onStep!(-1), 'Előző szám'),
            const SizedBox(width: 28),
            VelaPlayButton(playing: playing, size: 64, loading: loading, loadingRing: true, onPressed: onToggle),
            const SizedBox(width: 28),
            round(VelaIcons.next, onStep == null ? null : () => onStep!(1), 'Következő szám'),
          ]),
        ),
        Positioned(
          right: 12,
          bottom: 10,
          child: IconButton(
            tooltip: 'Teljes képernyő (F)',
            onPressed: onFullscreen,
            icon: const VelaSvgIcon(VelaIcons.grid, size: 18, color: Colors.white),
          ),
        ),
      ]),
    );
  }
}

class _GlassButton extends StatelessWidget {
  const _GlassButton({required this.icon, required this.label, this.onPressed});
  final VelaIcons icon;
  final String label;
  final VoidCallback? onPressed;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return OutlinedButton.icon(
      onPressed: onPressed,
      icon: VelaSvgIcon(icon, size: 16, color: onPressed == null ? c.textMuted : c.textPrimary),
      label: Text(label, style: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w600)),
      style: OutlinedButton.styleFrom(
        foregroundColor: c.textPrimary,
        backgroundColor: const Color(0x14FFFFFF),
        side: BorderSide(color: c.borderSubtle),
        shape: const StadiumBorder(),
        minimumSize: const Size(0, 38),
        padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s4),
      ),
    );
  }
}

/// A Most szól jobb panelje: Következik · Számok · Közreműködők.
class _SidePanel extends ConsumerStatefulWidget {
  const _SidePanel({required this.details, required this.songs});
  final VideoDetails details;
  final Widget songs;

  @override
  ConsumerState<_SidePanel> createState() => _SidePanelState();
}

class _SidePanelState extends ConsumerState<_SidePanel> {
  int _tab = 1;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final v = widget.details.video;
    const labels = ['Következik', 'Számok', 'Közreműködők'];
    Widget body;
    switch (_tab) {
      case 0:
        final s = ref.watch(playerProvider);
        final next = s.upcoming;
        body = next.isEmpty
            ? Padding(padding: const EdgeInsets.all(VelaSpace.s4), child: Text('A sorban nincs több elem.', style: VelaTypography.bodySm.copyWith(color: c.textMuted)))
            : ListView.builder(
                itemCount: next.length,
                itemBuilder: (_, i) {
                  final view = ref.watch(trackViewProvider(next[i]));
                  return ListTile(
                    dense: true,
                    leading: CoverBox(image: view.cover, size: 40, radius: 6),
                    title: Text(view.title, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
                    subtitle: Text(view.artist ?? '', maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
                    onTap: () => ref.read(playerProvider.notifier).jump(s.upcomingStart + i),
                  );
                },
              );
      case 2:
        Widget row(String k, String val) => Padding(
              padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s4, vertical: VelaSpace.s2),
              child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                SizedBox(width: 110, child: Text(k, style: VelaTypography.bodySm.copyWith(color: c.textMuted))),
                Expanded(child: Text(val, style: VelaTypography.body.copyWith(color: c.textPrimary))),
              ]),
            );
        body = ListView(children: [
          if (v.artist != null)
            InkWell(
              onTap: v.artistId == null
                  ? null
                  : () {
                      ref.read(nowPlayingOpenProvider.notifier).close();
                      ref.read(navProvider.notifier).go(ArtistDest(v.artistId!));
                    },
              child: row('Előadó', v.artist!),
            ),
          row('Típus', v.isConcert ? 'Koncertfelvétel' : 'Videóklip'),
          if (v.year != null) row('Év', '${v.year}'),
          if (v.resolution != null) row('Kép', [v.resolution!, ?v.codecLabel].join(' · ')),
          if (v.audioLabel != null) row('Hang', v.audioLabel!),
        ]);
      default:
        return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [_tabs(c, labels), const SizedBox(height: VelaSpace.s2), Expanded(child: widget.songs)]);
    }
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      _tabs(c, labels),
      const SizedBox(height: VelaSpace.s2),
      Expanded(child: GlassPanel(padding: const EdgeInsets.symmetric(vertical: VelaSpace.s3), child: body)),
    ]);
  }

  Widget _tabs(VelaColorScheme c, List<String> labels) => Row(children: [
        for (final (i, t) in labels.indexed)
          Flexible(
            child: Padding(
            padding: const EdgeInsets.only(right: VelaSpace.s4),
            child: InkWell(
              onTap: () => setState(() => _tab = i),
              child: Container(
                padding: const EdgeInsets.symmetric(vertical: 6),
                decoration: BoxDecoration(border: Border(bottom: BorderSide(color: i == _tab ? c.brandAmber : Colors.transparent, width: 2))),
                child: Text(t, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: i == _tab ? c.textPrimary : c.textSecondary)),
              ),
            ),
          ),
          ),
      ]);
}

/// A koncert számai bélyegképekkel (S2); klipnél az előadó többi videója.
class _SongList extends ConsumerWidget {
  const _SongList({required this.details, required this.current, required this.onTap});
  final VideoDetails details;
  final int current;
  final ValueChanged<VideoChapter> onTap;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final v = details.video;
    final chapters = details.chapters;
    if (chapters.isEmpty) {
      final others = [
        for (final o in ref.watch(videosProvider).value ?? const <Video>[])
          if (o.id != v.id && (v.artist == null || o.artist == v.artist)) o,
      ];
      return GlassPanel(
        padding: const EdgeInsets.all(VelaSpace.s4),
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Text(v.artist == null ? 'További videók' : 'Még ${v.artist}', style: VelaTypography.bodyLg.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
          const SizedBox(height: VelaSpace.s3),
          if (others.isEmpty)
            Text('Nincs több videó.', style: VelaTypography.bodySm.copyWith(color: c.textMuted))
          else
            Expanded(
              child: ListView.separated(
                itemCount: others.length,
                separatorBuilder: (_, _) => const SizedBox(height: VelaSpace.s4),
                itemBuilder: (_, i) => VideoCard(video: others[i], width: 300),
              ),
            ),
        ]),
      );
    }
    final total = chapters.isEmpty ? v.duration : chapters.last.end - chapters.first.start;
    return GlassPanel(
      padding: const EdgeInsets.symmetric(vertical: VelaSpace.s3),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(VelaSpace.s4, 0, VelaSpace.s4, VelaSpace.s2),
          child: Row(children: [
            Expanded(child: Text('Számok', style: VelaTypography.bodyLg.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary))),
            Text('${chapters.length} · ${videoTime(total)}', style: VelaTypography.mono.copyWith(fontSize: 11, color: c.textMuted)),
          ]),
        ),
        Expanded(
          child: ListView.builder(
            itemCount: chapters.length,
            itemBuilder: (_, i) => _SongRow(video: v, chapter: chapters[i], current: i == current, onTap: () => onTap(chapters[i])),
          ),
        ),
      ]),
    );
  }
}

class _SongRow extends ConsumerWidget {
  const _SongRow({required this.video, required this.chapter, required this.current, required this.onTap});
  final Video video;
  final VideoChapter chapter;
  final bool current;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final ch = chapter;
    final playing = ref.watch(playerProvider.select((s) => s.playing));
    // A bélyegkép a szám elejéről, kicsit beljebb (az első másodpercek gyakran sötétek).
    final thumbAt = ch.start + Duration(milliseconds: ((ch.endMs - ch.startMs) * 0.15).round().clamp(0, 30000));
    return Material(
      color: current ? c.brandAmber.withValues(alpha: 0.07) : Colors.transparent,
      child: InkWell(
        onTap: onTap,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s4, vertical: 7),
          child: Row(children: [
            Container(
              width: 72,
              height: 40,
              foregroundDecoration: current
                  ? BoxDecoration(borderRadius: BorderRadius.circular(6), border: Border.all(color: c.brandAmber, width: 2))
                  : null,
              child: ClipRRect(borderRadius: BorderRadius.circular(6), child: VideoFrame(videoId: video.id, at: thumbAt, fallback: video.poster)),
            ),
            const SizedBox(width: VelaSpace.s3),
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(ch.title,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: current ? c.brandAmber : c.textPrimary)),
                Text.rich(
                  TextSpan(children: [
                    TextSpan(text: videoTime(ch.start)),
                    if (ch.trackId != null) TextSpan(text: ' · a zenetárban', style: TextStyle(color: c.textSecondary)),
                  ]),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: VelaTypography.bodySm.copyWith(fontSize: 12, color: c.textMuted),
                ),
              ]),
            ),
            if (ch.trackFormat != null && ch.trackQuality != null) ...[
              FormatTag(ch.trackFormat!.replaceFirst(RegExp(r'^\S+\s'), ''), tone: toneOfServer(ch.trackQuality!)),
              const SizedBox(width: VelaSpace.s2),
            ],
            if (current)
              SizedBox(width: 44, child: Align(alignment: Alignment.centerRight, child: PlayingBars(playing: playing)))
            else
              SizedBox(
                width: 44,
                child: Text(videoTime(ch.length),
                    maxLines: 1, softWrap: false, textAlign: TextAlign.right, style: VelaTypography.mono.copyWith(fontSize: 11.5, color: c.textMuted)),
              ),
          ]),
        ),
      ),
    );
  }
}

/// Teljes képernyő: a kép kitölti a monitort; fent a cím, alul üveg sáv a gombokkal és a T3
/// idősávval. Esc, F vagy dupla kattintás: vissza.
class _Fullscreen extends ConsumerStatefulWidget {
  const _Fullscreen({required this.details, required this.controller, required this.picture, required this.onSeek, required this.onStep, required this.onToggle});
  final VideoDetails details;
  final MpvVideo? controller;
  final _Picture picture;
  final ValueChanged<Duration> onSeek;
  final void Function(int) onStep;
  final VoidCallback onToggle;

  @override
  ConsumerState<_Fullscreen> createState() => _FullscreenState();
}

class _FullscreenState extends ConsumerState<_Fullscreen> {
  bool _show = true;
  Timer? _hide;

  @override
  void initState() {
    super.initState();
    _wake();
  }

  @override
  void dispose() {
    _hide?.cancel();
    super.dispose();
  }

  void _wake() {
    if (!_show) setState(() => _show = true);
    _hide?.cancel();
    _hide = Timer(const Duration(seconds: 3), () {
      if (mounted) setState(() => _show = false);
    });
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final d = widget.details;
    final v = d.video;
    final s = ref.watch(playerProvider);
    final mine = s.current?.video?.id == v.id;
    final position = mine ? s.position : Duration.zero;
    final i = d.chapterAt(position);
    final controller = widget.controller;
    void close() => Navigator.of(context).maybePop();
    return Focus(
      autofocus: true,
      onKeyEvent: (_, e) {
        if (e is! KeyDownEvent) return KeyEventResult.ignored;
        if (e.logicalKey == LogicalKeyboardKey.escape || e.logicalKey == LogicalKeyboardKey.keyF) {
          close();
          return KeyEventResult.handled;
        }
        if (e.logicalKey == LogicalKeyboardKey.space) {
          widget.onToggle();
          return KeyEventResult.handled;
        }
        return KeyEventResult.ignored;
      },
      child: MouseRegion(
        cursor: _show ? MouseCursor.defer : SystemMouseCursors.none,
        onHover: (_) => _wake(),
        child: Scaffold(
            backgroundColor: Colors.black,
            body: Stack(fit: StackFit.expand, children: [
              if (controller != null && widget.picture == _Picture.ready)
                mk.Video(controller: controller.view, controls: mk.NoVideoControls, wakelock: false)
              else
                _Surface(video: v, controller: controller, picture: widget.picture, state: d.audioState, error: d.audioError),
              GestureDetector(behavior: HitTestBehavior.opaque, onTap: widget.onToggle, onDoubleTap: close),
              AnimatedOpacity(
                duration: VelaMotion.base,
                opacity: _show || !s.playing ? 1 : 0,
                child: Stack(children: [
                  const Positioned.fill(
                    child: IgnorePointer(
                      child: DecoratedBox(
                        decoration: BoxDecoration(
                          gradient: LinearGradient(
                            begin: Alignment.topCenter,
                            end: Alignment.bottomCenter,
                            colors: [Color(0x80000000), Color(0x00000000), Color(0x00000000), Color(0xBF000000)],
                            stops: [0, 0.2, 0.7, 1],
                          ),
                        ),
                      ),
                    ),
                  ),
                  Positioned(
                    left: 32,
                    top: 24,
                    child: Row(children: [
                      IconButton(tooltip: 'Vissza (Esc)', onPressed: close, icon: const VelaSvgIcon(VelaIcons.chevronLeft, size: 22, color: Colors.white)),
                      const SizedBox(width: 8),
                      Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                        Text(v.title, style: VelaTypography.bodyLg.copyWith(fontSize: 17, fontWeight: FontWeight.w700, color: Colors.white)),
                        Text([?v.artist, if (v.year != null) '${v.year}'].join(' · '), style: VelaTypography.bodySm.copyWith(color: const Color(0xB3FFFFFF))),
                      ]),
                    ]),
                  ),
                  if (i >= 0)
                    Positioned(
                      left: 32,
                      bottom: 132,
                      child: Container(
                        padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 10),
                        decoration: BoxDecoration(color: const Color(0x73000000), borderRadius: BorderRadius.circular(14)),
                        child: Text.rich(TextSpan(children: [
                          TextSpan(text: '${i + 1}/${d.chapters.length}  ', style: VelaTypography.mono.copyWith(fontSize: 11, color: c.brandAmber)),
                          TextSpan(text: d.chapters[i].title, style: VelaTypography.title.copyWith(color: Colors.white)),
                        ])),
                      ),
                    ),
                  Positioned(
                    left: 32,
                    right: 32,
                    bottom: 24,
                    child: GlassPanel(
                      radius: 20,
                      tint: const Color(0x990A0A0E),
                      padding: const EdgeInsets.symmetric(horizontal: 24, vertical: 14),
                      child: Row(children: [
                        IconButton(
                          tooltip: 'Előző szám',
                          onPressed: d.chapters.isEmpty ? null : () => widget.onStep(-1),
                          icon: const VelaSvgIcon(VelaIcons.previous, size: 20, color: Colors.white),
                        ),
                        const SizedBox(width: 6),
                        VelaPlayButton(playing: mine && s.playing, size: 44, loading: mine && s.loading, loadingRing: true, onPressed: widget.onToggle),
                        const SizedBox(width: 6),
                        IconButton(
                          tooltip: 'Következő szám',
                          onPressed: d.chapters.isEmpty ? null : () => widget.onStep(1),
                          icon: const VelaSvgIcon(VelaIcons.next, size: 20, color: Colors.white),
                        ),
                        const SizedBox(width: 20),
                        Expanded(
                          child: Padding(
                            padding: const EdgeInsets.only(top: 6),
                            child: VelaChapterSeekBar(
                              position: position,
                              duration: v.duration,
                              starts: [for (final ch in d.chapters) ch.start],
                              light: true,
                              onSeek: v.audioReady ? widget.onSeek : null,
                              preview: (at) {
                                final j = d.chapterAt(at);
                                return VelaSeekPreview(
                                  image: VideoFrame(videoId: v.id, at: at, fallback: v.poster),
                                  label: '${j >= 0 ? '${d.chapters[j].title} · ' : ''}${videoTime(at)}',
                                );
                              },
                            ),
                          ),
                        ),
                        const SizedBox(width: 16),
                        IconButton(tooltip: 'Kilépés a teljes képernyőből', onPressed: close, icon: const VelaSvgIcon(VelaIcons.close, size: 20, color: Colors.white)),
                      ]),
                    ),
                  ),
                ]),
              ),
            ]),
          ),
      ),
    );
  }
}
