/// Videók fül (L3) és a videólejátszó (A · Márkaterv): fent a kép, alatta a most szóló szám,
/// a címkék, a gombok és a számlista bélyegképekkel (S2); T3 idősáv. Fekvő helyzetben teljes
/// képernyő. A hangot a Vela-motor adja; ha az app a háttérbe megy, a kép megáll, a hang szól
/// tovább (P2).
library;

import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';
import 'package:video_player/video_player.dart';

import '../now/now_playing.dart' show openNowPlaying;
import '../widgets.dart';

/// Idő órával, ha kell: `1:21:02`, `4:12`.
String videoTime(Duration d) {
  final h = d.inHours, m = d.inMinutes % 60, s = (d.inSeconds % 60).toString().padLeft(2, '0');
  return h > 0 ? '$h:${m.toString().padLeft(2, '0')}:$s' : '$m:$s';
}

/// A videó lejátszójának megnyitása (teljes képernyős oldal a fülek fölött); [play]: indul is.
Future<void> openVideo(BuildContext context, int id, {bool play = false}) =>
    Navigator.of(context, rootNavigator: true).push(MaterialPageRoute<void>(builder: (_) => VideoPlayerPage(id: id, autoplay: play)));

/// Előnézeti képkocka a szerverről (a tokennel); amíg nincs meg, a poszter.
class VideoFrame extends ConsumerWidget {
  const VideoFrame({super.key, required this.videoId, required this.at, this.poster});
  final int videoId;
  final Duration at;
  final String? poster;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final session = ref.watch(sessionProvider).value;
    final still = poster == null ? null : ref.watch(coverImageProvider((poster, 512)));
    Widget fallback() => still == null ? const ColoredBox(color: Color(0xFF111114)) : Image(image: still, fit: BoxFit.cover);
    if (session is! LoggedIn) return fallback();
    return Image.network(
      session.client.videoFrameUri(videoId, at.inMilliseconds).toString(),
      headers: session.client.authHeaders,
      fit: BoxFit.cover,
      gaplessPlayback: true,
      errorBuilder: (_, _, _) => fallback(),
      frameBuilder: (_, child, frame, sync) => frame == null && !sync ? fallback() : child,
    );
  }
}

/// Poszter 16:9-ben a hosszal (és a felbontással).
class _Poster extends ConsumerWidget {
  const _Poster({required this.video, required this.width});
  final Video video;
  final double width;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final image = ref.watch(coverImageProvider((video.poster, 512)));
    Widget tag(String text, {Color? color}) => Container(
          padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
          decoration: BoxDecoration(color: const Color(0x99000000), borderRadius: BorderRadius.circular(4)),
          child: Text(text, style: VelaTypography.mono.copyWith(fontSize: 10, color: color ?? Colors.white)),
        );
    final res = [?video.resolution, if (video.hdr != null) 'HDR'].join(' ');
    return ClipRRect(
      borderRadius: BorderRadius.circular(10),
      child: SizedBox(
        width: width,
        height: width * 9 / 16,
        child: Stack(fit: StackFit.expand, children: [
          image == null
              ? DecoratedBox(
                  decoration: BoxDecoration(gradient: LinearGradient(colors: [c.brandViolet.withValues(alpha: 0.35), const Color(0xFF111114)])),
                  child: Center(child: VelaSvgIcon(VelaIcons.monitor, size: 24, color: c.textMuted)),
                )
              : Image(image: image, fit: BoxFit.cover),
          if (res.isNotEmpty) Positioned(left: 6, top: 6, child: tag(res, color: video.hdr != null ? c.brandAmber : null)),
          Positioned(right: 6, bottom: 6, child: tag(videoTime(video.duration))),
        ]),
      ),
    );
  }
}

/// A Videók fül (L3): fent a legutóbbi koncert, alatta a Klipek és a Koncertek sorai.
class VideosPage extends ConsumerWidget {
  const VideosPage({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final async = ref.watch(videosProvider);
    return Scaffold(
      backgroundColor: const Color(0xFF0A0A0C),
      body: switch (async) {
        AsyncData(:final value) when value.isEmpty => SafeArea(
            child: Padding(
              padding: const EdgeInsets.all(pageMargin),
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text('Videók', style: VelaTypography.h2.copyWith(fontSize: 28, color: c.textPrimary)),
                const SizedBox(height: 24),
                const EmptyNote(title: 'Még nincs videó', text: 'Videómappát a webes adminban lehet hozzáadni; a klipek és a koncertek utána itt jelennek meg.'),
              ]),
            ),
          ),
        AsyncData(:final value) => RefreshIndicator(onRefresh: () => ref.refresh(videosProvider.future), child: _List(videos: value)),
        AsyncError(:final error) => SafeArea(child: LoadError(error: error, onRetry: () => ref.invalidate(videosProvider))),
        _ => const Loading(),
      },
    );
  }
}

/// Vízszintes videósor (poszter, cím, előadó); koppintásra a videó nyílik és szól.
class VideoStrip extends StatelessWidget {
  const VideoStrip({super.key, required this.videos});
  final List<Video> videos;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final list = videos;
    return SizedBox(
      height: 150 * 9 / 16 + 50,
      child: ListView.separated(
        scrollDirection: Axis.horizontal,
        padding: const EdgeInsets.symmetric(horizontal: pageMargin),
        itemCount: list.length,
        separatorBuilder: (_, _) => const SizedBox(width: 12),
        itemBuilder: (_, i) {
          final v = list[i];
          return Semantics(
            button: true,
            label: '${v.title}${v.artist == null ? '' : ', ${v.artist}'}',
            child: GestureDetector(
              behavior: HitTestBehavior.opaque,
              onTap: () => openVideo(context, v.id, play: v.audioReady),
              child: SizedBox(
                width: 150,
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  _Poster(video: v, width: 150),
                  const SizedBox(height: 6),
                  Text(v.title, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
                  Text(v.artist ?? '', maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.caption.copyWith(color: c.textMuted)),
                ]),
              ),
            ),
          );
        },
      ),
    );
  }
}

class _List extends ConsumerWidget {
  const _List({required this.videos});
  final List<Video> videos;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final concerts = [for (final v in videos) if (v.isConcert) v]..sort((a, b) => b.id.compareTo(a.id));
    final clips = [for (final v in videos) if (!v.isConcert) v];
    final featured = concerts.firstOrNull ?? ([...videos]..sort((a, b) => b.id.compareTo(a.id))).first;
    final image = ref.watch(coverImageProvider((featured.poster, 1024)));
    final top = MediaQuery.paddingOf(context).top;
    final kicker = [featured.isConcert ? 'KONCERT' : 'KLIP', if (featured.chapterCount > 0) '${featured.chapterCount} SZÁM', ?featured.resolution].join(' · ');

    Widget row(String title, List<Video> list) => Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          SectionTitle(title, padding: const EdgeInsets.fromLTRB(pageMargin, 20, pageMargin, 10)),
          VideoStrip(videos: list),
        ]);

    return ListView(padding: EdgeInsets.only(bottom: bottomGap(context) + 80), children: [
      SizedBox(
        height: 330 + top,
        child: Stack(fit: StackFit.expand, children: [
          if (image != null) Image(image: image, fit: BoxFit.cover) else const ColoredBox(color: Color(0xFF111114)),
          const DecoratedBox(
            decoration: BoxDecoration(
              gradient: LinearGradient(
                begin: Alignment.topCenter,
                end: Alignment.bottomCenter,
                colors: [Color(0x80000000), Color(0x00000000), Color(0xFF0A0A0C)],
                stops: [0, 0.3, 1],
              ),
            ),
          ),
          Positioned(
            left: pageMargin,
            top: top + 14,
            child: Text('Videók', style: VelaTypography.h2.copyWith(fontSize: 28, color: Colors.white, shadows: const [Shadow(blurRadius: 12)])),
          ),
          Positioned(
            left: pageMargin,
            right: pageMargin,
            bottom: 4,
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(kicker, style: VelaTypography.mono.copyWith(fontSize: 10.5, fontWeight: FontWeight.w600, letterSpacing: 1, color: c.brandAmber)),
              const SizedBox(height: 3),
              Text(featured.title, maxLines: 2, overflow: TextOverflow.ellipsis, style: VelaTypography.h2.copyWith(fontSize: 24, color: Colors.white)),
              Text([?featured.artist, if (featured.year != null) '${featured.year}'].join(' · '), style: VelaTypography.body.copyWith(color: c.textSecondary)),
              const SizedBox(height: 12),
              Row(children: [
                SizedBox(
                  width: 168,
                  child: PillButton(label: 'Lejátszás', icon: VelaIcons.play, onPressed: featured.audioReady ? () => openVideo(context, featured.id, play: true) : null),
                ),
                const SizedBox(width: 10),
                SizedBox(
                  width: 150,
                  child: PillButton(label: featured.isConcert ? 'Számok' : 'Részletek', icon: VelaIcons.list, primary: false, onPressed: () => openVideo(context, featured.id)),
                ),
              ]),
            ]),
          ),
        ]),
      ),
      if (clips.isNotEmpty) row('Klipek', clips),
      if (concerts.isNotEmpty) row('Koncertek', concerts),
    ]);
  }
}

/// A videó lejátszója.
class VideoPlayerPage extends ConsumerWidget {
  const VideoPlayerPage({super.key, required this.id, this.autoplay = false});
  final int id;
  final bool autoplay;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final async = ref.watch(videoDetailsProvider(id));
    return Scaffold(
      backgroundColor: const Color(0xFF0A0A0C),
      body: switch (async) {
        AsyncData(:final value) => _Player(details: value, autoplay: autoplay),
        AsyncError(:final error) => SafeArea(
            child: Column(children: [const BackRow(), Expanded(child: LoadError(error: error, onRetry: () => ref.invalidate(videoDetailsProvider(id))))]),
          ),
        _ => const SafeArea(child: Column(children: [BackRow(), Expanded(child: Loading())])),
      },
    );
  }
}

enum _Picture { loading, ready, failed }

class _Player extends ConsumerStatefulWidget {
  const _Player({required this.details, required this.autoplay});
  final VideoDetails details;
  final bool autoplay;

  @override
  ConsumerState<_Player> createState() => _PlayerState();
}

class _PlayerState extends ConsumerState<_Player> with WidgetsBindingObserver {
  VideoPlayerController? _controller;
  VideoSync? _sync;
  _Picture _picture = _Picture.loading;
  bool _controls = true;
  Timer? _hide;

  Video get _video => widget.details.video;
  List<VideoChapter> get _chapters => widget.details.chapters;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    unawaited(_open());
    if (widget.autoplay) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted && ref.read(playerProvider).current?.video?.id != _video.id) _play();
      });
    }
    _wake();
  }

  Future<void> _open() async {
    final session = ref.read(sessionProvider).value;
    if (session is! LoggedIn || widget.details.audioState != 'kesz') return;
    final controller = VideoPlayerController.networkUrl(
      session.client.videoFileUri(_video.id, container: _video.container),
      httpHeaders: session.client.authHeaders,
      videoPlayerOptions: VideoPlayerOptions(mixWithOthers: true),
    );
    try {
      await controller.initialize();
      if (!controller.value.isInitialized) throw StateError(controller.value.errorDescription ?? 'a videó nem nyílt meg');
      await controller.setVolume(0);
    } catch (_) {
      await controller.dispose();
      if (mounted) setState(() => _picture = _Picture.failed);
      return;
    }
    if (!mounted) {
      await controller.dispose();
      return;
    }
    setState(() {
      _controller = controller;
      _picture = _Picture.ready;
      _sync = VideoSync(ref: ref, controller: VideoPlayerSurface(controller), videoId: _video.id);
    });
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    // P2: a háttérben a kép áll, a hang szól tovább.
    _sync?.suspended = state != AppLifecycleState.resumed;
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    _hide?.cancel();
    _sync?.dispose();
    unawaited(_controller?.dispose());
    unawaited(SystemChrome.setEnabledSystemUIMode(SystemUiMode.edgeToEdge));
    super.dispose();
  }

  void _play([Duration start = Duration.zero]) {
    final ok = ref.read(playerProvider.notifier).playVideo(_video, start: start);
    if (!ok) {
      ref.read(toastProvider.notifier).show(_video.audioReady ? 'A videó most nem indítható' : 'A hangsáv még készül', tone: ToastTone.info);
    }
  }

  bool get _mine => ref.read(playerProvider).current?.video?.id == _video.id;

  void _toggle() {
    if (_mine) {
      ref.read(playerProvider.notifier).togglePlay();
    } else {
      _play();
    }
    _wake();
  }

  void _seek(Duration to) {
    _mine ? ref.read(playerProvider.notifier).seek(to) : _play(to);
    _wake();
  }

  void _step(int delta) {
    final s = ref.read(playerProvider);
    final i = widget.details.chapterAt(s.position);
    if (delta < 0 && i >= 0 && s.position - _chapters[i].start > const Duration(seconds: 3)) return _seek(_chapters[i].start);
    final j = i < 0 ? (delta > 0 ? 0 : -1) : i + delta;
    if (j >= 0 && j < _chapters.length) _seek(_chapters[j].start);
  }

  void _wake() {
    if (!_controls) setState(() => _controls = true);
    _hide?.cancel();
    _hide = Timer(const Duration(seconds: 3), () {
      if (mounted && ref.read(playerProvider).playing) setState(() => _controls = false);
    });
  }

  void _tapPicture() {
    if (_controls) {
      _hide?.cancel();
      setState(() => _controls = false);
    } else {
      _wake();
    }
  }

  void _audioOnly() {
    if (!_mine) _play();
    final nav = Navigator.of(context);
    nav.pop();
    openNowPlaying(nav.context);
  }

  @override
  Widget build(BuildContext context) {
    final landscape = MediaQuery.orientationOf(context) == Orientation.landscape;
    unawaited(SystemChrome.setEnabledSystemUIMode(landscape ? SystemUiMode.immersiveSticky : SystemUiMode.edgeToEdge));
    final s = ref.watch(playerProvider);
    final mine = s.current?.video?.id == _video.id;
    final position = mine ? s.position : Duration.zero;
    final current = mine ? widget.details.chapterAt(position) : -1;
    final picture = _picture == _Picture.ready && _controller != null
        ? Center(child: AspectRatio(aspectRatio: _controller!.value.aspectRatio, child: VideoPlayer(_controller!)))
        : _Still(video: _video, state: widget.details.audioState, error: widget.details.audioError, failed: _picture == _Picture.failed);
    final overlay = _Overlay(
      show: _controls || !(mine && s.playing),
      landscape: landscape,
      title: current >= 0 ? _chapters[current].title : _video.title,
      subtitle: current >= 0 ? '${_video.title} · ${current + 1}/${_chapters.length}' : (_video.artist ?? ''),
      playing: mine && s.playing,
      loading: mine && s.loading,
      onToggle: _video.audioReady ? _toggle : null,
      onStep: _chapters.isEmpty ? null : _step,
      onClose: () => Navigator.of(context).maybePop(),
      seekBar: VelaChapterSeekBar(
        position: position,
        duration: _video.duration,
        starts: [for (final ch in _chapters) ch.start],
        light: true,
        onSeek: _video.audioReady ? _seek : null,
        preview: (at) {
          final i = widget.details.chapterAt(at);
          return VelaSeekPreview(
            image: VideoFrame(videoId: _video.id, at: at, poster: _video.poster),
            label: '${i >= 0 ? '${_chapters[i].title} · ' : ''}${videoTime(at)}',
          );
        },
      ),
    );
    // A koppintásokat a gombok mögötti réteg kapja: a gombok így nem várnak a dupla koppintásra.
    final stage = ColoredBox(
      color: Colors.black,
      child: Stack(fit: StackFit.expand, children: [
        picture,
        LayoutBuilder(
          builder: (context, box) => GestureDetector(
            behavior: HitTestBehavior.opaque,
            onTap: _tapPicture,
            onDoubleTapDown: (d) {
              // Dupla koppintás a kép bal / jobb felén: 10 mp vissza / előre.
              _seek(position + Duration(seconds: d.localPosition.dx < box.maxWidth / 2 ? -10 : 10));
            },
            onDoubleTap: () {},
          ),
        ),
        overlay,
      ]),
    );

    if (landscape) return stage;

    final c = context.vela;
    final v = _video;
    final badges = <(String, TagTone)>[
      ([?v.resolution, v.dynamicRange].join(' · '), v.hdr != null ? TagTone.hiRes : TagTone.neutral),
      if (v.codecLabel != null) (v.codecLabel!, TagTone.neutral),
      if (v.audioLabel != null) (v.audioLabel!, (v.audioRate ?? 0) > 48000 || (v.audioBits ?? 16) > 16 ? TagTone.hiRes : TagTone.cd),
    ];
    final top = MediaQuery.paddingOf(context).top;
    return Column(children: [
      Container(color: Colors.black, height: top),
      AspectRatio(aspectRatio: 16 / 9, child: stage),
      Expanded(
        child: ListView(padding: EdgeInsets.only(bottom: MediaQuery.paddingOf(context).bottom + 20), children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(pageMargin - 6, 16, pageMargin - 6, 0),
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: 6),
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Text(
                    current >= 0 ? 'MOST SZÓL · ${current + 1}/${_chapters.length}' : (v.isConcert ? 'KONCERT' : 'KLIP'),
                    style: VelaTypography.mono.copyWith(fontSize: 10.5, fontWeight: FontWeight.w600, letterSpacing: 1, color: c.brandAmber),
                  ),
                  const SizedBox(height: 2),
                  Text(current >= 0 ? _chapters[current].title : v.title,
                      maxLines: 2, overflow: TextOverflow.ellipsis, style: VelaTypography.h2.copyWith(fontSize: 22, color: c.textPrimary)),
                  Text([if (current >= 0) v.title, ?v.artist, if (v.year != null) '${v.year}'].join(' · '),
                      maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.body.copyWith(color: c.textSecondary)),
                  const SizedBox(height: 10),
                  Wrap(spacing: 6, runSpacing: 6, children: [for (final (t, tone) in badges) FormatTag(t, tone: tone)]),
                  const SizedBox(height: 14),
                ]),
              ),
              Row(children: [
                Expanded(child: PillButton(label: 'Csak a hang', icon: VelaIcons.music, primary: false, onPressed: v.audioReady ? _audioOnly : null)),
              ]),
            ]),
          ),
          if (_chapters.isNotEmpty) ...[
            SmallCaps('Számok · ${_chapters.length}', padding: const EdgeInsets.fromLTRB(pageMargin, 22, pageMargin, 6)),
            for (var i = 0; i < _chapters.length; i++)
              _SongRow(video: v, chapter: _chapters[i], index: i, current: i == current, onTap: () => _seek(_chapters[i].start)),
          ],
        ]),
      ),
    ]);
  }
}

/// A kép helyett: a hangsáv készül, hibás, vagy a kép nem játszható.
class _Still extends ConsumerWidget {
  const _Still({required this.video, required this.state, this.error, required this.failed});
  final Video video;
  final String state;
  final String? error;
  final bool failed;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final poster = ref.watch(coverImageProvider((video.poster, 1024)));
    final (title, text) = switch (state) {
      'hiba' => ('A hangsáv nem vonható ki', error ?? 'A szerver nem tudta kivonni a videó hangját.'),
      'kesz' when failed => ('A kép nem játszható le ezen a telefonon', 'A hang így is szól a Vela-motoron.'),
      'kesz' => (null, null),
      _ => ('A hangsáv még készül', 'Pár perc, és indulhat.'),
    };
    return Stack(fit: StackFit.expand, children: [
      if (poster != null) Opacity(opacity: title == null ? 1 : 0.3, child: Image(image: poster, fit: BoxFit.cover)),
      if (title != null)
        Center(
          child: Padding(
            padding: const EdgeInsets.all(24),
            child: Column(mainAxisSize: MainAxisSize.min, children: [
              VelaSvgIcon(VelaIcons.warning, size: 26, color: c.statusWarning),
              const SizedBox(height: 8),
              Text(title, textAlign: TextAlign.center, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
              Text(text!, textAlign: TextAlign.center, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
            ]),
          ),
        ),
    ]);
  }
}

/// A kép fölött: bezárás, cím (fekvőben), előző / lejátszás / következő, T3 idősáv.
class _Overlay extends StatelessWidget {
  const _Overlay({
    required this.show,
    required this.landscape,
    required this.title,
    required this.subtitle,
    required this.playing,
    required this.loading,
    required this.onToggle,
    required this.onStep,
    required this.onClose,
    required this.seekBar,
  });
  final bool show;
  final bool landscape;
  final String title;
  final String subtitle;
  final bool playing;
  final bool loading;
  final VoidCallback? onToggle;
  final void Function(int)? onStep;
  final VoidCallback onClose;
  final Widget seekBar;

  @override
  Widget build(BuildContext context) {
    final pad = landscape ? 24.0 : 12.0;
    Widget round(VelaIcons icon, VoidCallback? onTap, String label) => Semantics(
          button: true,
          label: label,
          child: GestureDetector(
            onTap: onTap,
            child: Container(
              width: 46,
              height: 46,
              decoration: const BoxDecoration(color: Color(0x66000000), shape: BoxShape.circle),
              alignment: Alignment.center,
              child: VelaSvgIcon(icon, size: 22, color: onTap == null ? const Color(0x66FFFFFF) : Colors.white),
            ),
          ),
        );
    final close = IconButton(
      tooltip: 'Bezárás',
      onPressed: onClose,
      icon: const VelaSvgIcon(VelaIcons.chevronDown, size: 24, color: Colors.white),
    );
    final faded = IgnorePointer(
      ignoring: !show,
      child: AnimatedOpacity(
        duration: const Duration(milliseconds: 200),
        opacity: show ? 1 : 0,
        child: DecoratedBox(
          decoration: const BoxDecoration(
            gradient: LinearGradient(
              begin: Alignment.topCenter,
              end: Alignment.bottomCenter,
              colors: [Color(0x73000000), Color(0x00000000), Color(0x00000000), Color(0x99000000)],
              stops: [0, 0.3, 0.6, 1],
            ),
          ),
          child: Stack(children: [
            Positioned(
              left: pad - 4,
              top: landscape ? 12 : 4,
              right: pad,
              child: Row(children: [
                if (landscape) close else const SizedBox(width: 48, height: 48),
                if (landscape)
                  Expanded(
                    child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                      Text(title, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w700, color: Colors.white)),
                      Text(subtitle, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.caption.copyWith(color: const Color(0xB3FFFFFF))),
                    ]),
                  ),
              ]),
            ),
            Center(
              child: Row(mainAxisSize: MainAxisSize.min, children: [
                round(VelaIcons.previous, onStep == null ? null : () => onStep!(-1), 'Előző szám'),
                SizedBox(width: landscape ? 36 : 26),
                VelaPlayButton(playing: playing, size: 58, loading: loading, loadingRing: true, onPressed: onToggle),
                SizedBox(width: landscape ? 36 : 26),
                round(VelaIcons.next, onStep == null ? null : () => onStep!(1), 'Következő szám'),
              ]),
            ),
            Positioned(left: pad, right: pad, bottom: landscape ? 14 : 2, child: seekBar),
          ]),
        ),
      ),
    );
    // Állóban a bezárás mindig látszik (a kép fölött, árnyékkal).
    if (landscape) return faded;
    return Stack(children: [
      Positioned.fill(child: faded),
      Positioned(
        left: pad - 4,
        top: 4,
        child: DecoratedBox(decoration: const BoxDecoration(color: Color(0x40000000), shape: BoxShape.circle), child: close),
      ),
    ]);
  }
}

/// S2: a koncert egy száma bélyegképpel; jobbra a zenetárbeli minőség, ha megvan.
class _SongRow extends ConsumerWidget {
  const _SongRow({required this.video, required this.chapter, required this.index, required this.current, required this.onTap});
  final Video video;
  final VideoChapter chapter;
  final int index;
  final bool current;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final ch = chapter;
    final playing = ref.watch(playerProvider.select((s) => s.playing));
    final thumbAt = ch.start + Duration(milliseconds: ((ch.endMs - ch.startMs) * 0.15).round().clamp(0, 30000));
    return Semantics(
      button: true,
      label: '${index + 1}. ${ch.title}${current ? ', most szól' : ''}',
      child: InkWell(
        onTap: onTap,
        child: Container(
          color: current ? c.brandAmber.withValues(alpha: 0.07) : null,
          padding: const EdgeInsets.symmetric(horizontal: pageMargin, vertical: 7),
          child: Row(children: [
            Container(
              width: 72,
              height: 40,
              foregroundDecoration: current ? BoxDecoration(borderRadius: BorderRadius.circular(6), border: Border.all(color: c.brandAmber, width: 2)) : null,
              child: ClipRRect(borderRadius: BorderRadius.circular(6), child: VideoFrame(videoId: video.id, at: thumbAt, poster: video.poster)),
            ),
            const SizedBox(width: 12),
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(ch.title,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: current ? c.brandAmber : c.textPrimary)),
                Text([videoTime(ch.start), if (ch.trackId != null) 'a zenetárban'].join(' · '),
                    maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.caption.copyWith(color: c.textMuted)),
              ]),
            ),
            if (ch.trackFormat != null && ch.trackQuality != null) ...[
              const SizedBox(width: 8),
              FormatTag(ch.trackFormat!.replaceFirst(RegExp(r'^\S+\s'), ''), tone: toneOfServer(ch.trackQuality!)),
            ],
            const SizedBox(width: 8),
            SizedBox(
              width: 40,
              child: current
                  ? Align(alignment: Alignment.centerRight, child: PlayingBars(playing: playing))
                  : Text(videoTime(ch.length), maxLines: 1, softWrap: false, textAlign: TextAlign.right, style: VelaTypography.mono.copyWith(fontSize: 11.5, color: c.textMuted)),
            ),
          ]),
        ),
      ),
    );
  }
}
