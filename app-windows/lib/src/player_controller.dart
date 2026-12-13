import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:vela_engine/vela_engine.dart';

import 'settings.dart';

/// Új lejátszó a megadott eszközön (tesztben helyettesíthető).
typedef EngineFactory = PlaybackEngine Function({String? deviceId, required HoldPolicy hold});

final engineFactoryProvider = Provider<EngineFactory>(
  (ref) => ({deviceId, required hold}) => RustPlaybackEngine.open(deviceId: deviceId, hold: hold),
);

final mediaLibraryProvider = Provider<MediaLibrary>((ref) => const RustMediaLibrary());

/// Egy szám címkéi, borítója, formátuma. Csak amíg látszik, addig marad a memóriában.
final trackMetaProvider = FutureProvider.autoDispose.family<TrackMeta, String>(
  (ref, path) => ref.watch(mediaLibraryProvider).readTrack(path),
);

/// A kimeneti eszközök (a menü megnyitásakor frissül).
final devicesProvider = FutureProvider.autoDispose<List<AudioDevice>>(
  (ref) => ref.watch(mediaLibraryProvider).listDevices(),
);

/// Rövid üzenet a felületnek (hibás fájl, hozzáadott számok…). Az [id] miatt az azonos
/// szövegű, egymás utáni üzenetek is megjelennek.
@immutable
final class Notice {
  const Notice(this.id, this.text);
  final int id;
  final String text;
}

/// Amit a felület a lejátszóból lát.
@immutable
final class PlayerViewState {
  const PlayerViewState({
    this.queue = const [],
    this.index,
    this.state = PlaybackState.stopped,
    this.position = Duration.zero,
    this.source,
    this.output,
    this.verdict,
    this.device,
    this.deviceOpen = false,
    this.outputError,
    this.notice,
  });

  final List<String> queue;

  /// A szóló (vagy épp induló) szám helye a sorban.
  final int? index;
  final PlaybackState state;
  final Duration position;

  /// A szóló szám formátuma, a kimenet formátuma és a jelút – a motor jelzése szerint.
  final SourceFormat? source;
  final OutputFormat? output;
  final PathVerdict? verdict;

  /// A legutóbb megnyitott kimeneti eszköz neve.
  final String? device;
  final bool deviceOpen;

  /// A kimenet hibája (pl. kihúzták a DAC-ot); ilyenkor a lejátszás szünetel.
  final String? outputError;
  final Notice? notice;

  bool get playing => state == PlaybackState.playing;
  bool get hasQueue => queue.isNotEmpty;
  String? get currentPath => index != null && index! < queue.length ? queue[index!] : null;
  Duration? get duration {
    final secs = source?.durationSecs;
    return secs == null ? null : Duration(microseconds: (secs * 1e6).round());
  }

  PlayerViewState copyWith({
    List<String>? queue,
    int? Function()? index,
    PlaybackState? state,
    Duration? position,
    SourceFormat? Function()? source,
    OutputFormat? Function()? output,
    PathVerdict? Function()? verdict,
    String? Function()? device,
    bool? deviceOpen,
    String? Function()? outputError,
    Notice? notice,
  }) =>
      PlayerViewState(
        queue: queue ?? this.queue,
        index: index != null ? index() : this.index,
        state: state ?? this.state,
        position: position ?? this.position,
        source: source != null ? source() : this.source,
        output: output != null ? output() : this.output,
        verdict: verdict != null ? verdict() : this.verdict,
        device: device != null ? device() : this.device,
        deviceOpen: deviceOpen ?? this.deviceOpen,
        outputError: outputError != null ? outputError() : this.outputError,
        notice: notice ?? this.notice,
      );
}

final playerProvider = NotifierProvider<PlayerController, PlayerViewState>(PlayerController.new);

/// A lejátszó vezérlése és az események → felületi állapot.
class PlayerController extends Notifier<PlayerViewState> {
  PlaybackEngine? _engine;
  StreamSubscription<EngineEvent>? _events;
  var _noticeId = 0;

  @override
  PlayerViewState build() {
    ref.onDispose(_closeEngine);
    _openEngine(ref.read(outputSettingsProvider));
    ref.listen(outputSettingsProvider, (prev, next) {
      if (prev?.deviceId != next.deviceId) {
        _switchDevice(next);
      } else if (prev?.hold != next.hold) {
        _engine?.hold = next.hold;
      }
    });
    return const PlayerViewState();
  }

  void _openEngine(OutputSettings settings) {
    final engine = ref.read(engineFactoryProvider)(deviceId: settings.deviceId, hold: settings.hold);
    _engine = engine;
    _events = engine.events.listen(_onEvent);
  }

  void _closeEngine() {
    unawaited(_events?.cancel());
    final engine = _engine;
    _events = null;
    _engine = null;
    if (engine != null) unawaited(engine.dispose());
  }

  /// Másik eszközre vált: a régi lejátszó elengedi a DAC-ot, az új ugyanonnan folytatja.
  void _switchDevice(OutputSettings settings) {
    final s = state;
    _closeEngine();
    _openEngine(settings);
    state = s.copyWith(deviceOpen: false, output: () => null, verdict: () => null, outputError: () => null);
    final index = s.index;
    if (s.queue.isEmpty || index == null || s.state == PlaybackState.stopped || s.state == PlaybackState.ended) return;
    final engine = _engine!;
    engine.load(s.queue, start: index);
    if (s.position > const Duration(seconds: 1)) engine.seek(s.position);
    if (s.state == PlaybackState.paused) engine.pause();
  }

  void _onEvent(EngineEvent e) {
    switch (e) {
      case TrackStarted():
        state = state.copyWith(
          index: () => e.index,
          source: () => e.source,
          output: () => e.output,
          verdict: () => e.verdict,
          position: Duration.zero,
        );
      case Seeked():
        state = state.copyWith(index: () => e.index, position: _dur(e.secs));
      case PositionChanged():
        state = state.copyWith(index: () => e.index, position: _dur(e.secs));
      case StateChanged():
        state = state.copyWith(state: e.state, outputError: e.state == PlaybackState.playing ? () => null : null);
      case DeviceOpened():
        state = state.copyWith(device: () => e.device, output: () => e.output, deviceOpen: true, outputError: () => null);
      case DeviceReleased():
        state = state.copyWith(deviceOpen: false);
      case TrackFailed():
        _notify('Nem játszható: ${_name(e.path)} – ${e.message}');
      case OutputFailed():
        state = state.copyWith(outputError: () => e.message, deviceOpen: false);
    }
  }

  void _notify(String text) => state = state.copyWith(notice: Notice(++_noticeId, text));

  /// Fájlok és mappák megnyitása: új sor (és lejátszás), vagy [append] esetén a sor végére.
  Future<void> openPaths(List<String> paths, {bool append = false}) async {
    final List<String> files;
    try {
      files = await ref.read(mediaLibraryProvider).collectAudioFiles(paths);
    } catch (e) {
      _notify('Nem sikerült megnyitni: $e');
      return;
    }
    if (files.isEmpty) {
      _notify('Nincs benne lejátszható fájl (FLAC, ALAC, WAV, AIFF, DSF, DFF).');
      return;
    }
    final engine = _engine;
    if (engine == null) return;
    if (append && state.hasQueue) {
      engine.append(files);
      state = state.copyWith(queue: [...state.queue, ...files]);
      _notify(files.length == 1 ? '1 szám a sor végére került.' : '${files.length} szám a sor végére került.');
    } else {
      engine.load(files);
      state = state.copyWith(
        queue: files,
        index: () => 0,
        position: Duration.zero,
        source: () => null,
        verdict: () => null,
        outputError: () => null,
      );
    }
  }

  void togglePlay() {
    final s = state;
    if (s.state == PlaybackState.ended || s.state == PlaybackState.stopped) {
      if (s.hasQueue) _engine?.jump(s.state == PlaybackState.ended ? 0 : s.index ?? 0);
      return;
    }
    if (s.outputError != null) {
      _engine?.play();
      return;
    }
    _engine?.togglePause();
  }

  void next() => _engine?.next();
  void previous() => _engine?.previous();
  void jump(int index) => _engine?.jump(index);
  void stop() => _engine?.stop();

  void seek(Duration position) {
    state = state.copyWith(position: position);
    _engine?.seek(position);
  }

  void seekRelative(Duration delta) => _engine?.seekRelative(delta);

  static Duration _dur(double secs) => Duration(microseconds: (secs * 1e6).round());

  static String _name(String path) => path.split(RegExp(r'[\\/]')).last;
}
