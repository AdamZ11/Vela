import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:vela_api/vela_api.dart' as api;
import 'package:vela_engine/vela_engine.dart';

import 'server/session.dart';
import 'settings.dart';

/// Új lejátszó a megadott eszközön (tesztben helyettesíthető). [nativeDsd]: ASIO-n a DSD
/// natívan menjen, ha a meghajtó tudja.
typedef EngineFactory = PlaybackEngine Function({String? deviceId, required HoldPolicy hold, bool nativeDsd});

final engineFactoryProvider = Provider<EngineFactory>(
  (ref) => ({deviceId, required hold, nativeDsd = true}) =>
      RustPlaybackEngine.open(deviceId: deviceId, hold: hold, nativeDsd: nativeDsd),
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

/// Egy szám a sorban: helyi fájl, vagy a szerver száma (ekkor a [location] a stream címe).
@immutable
final class QueueItem {
  const QueueItem.file(this.location) : track = null;
  const QueueItem.server(this.location, api.Track this.track);

  final String location;
  final api.Track? track;

  bool get isServer => track != null;

  @override
  bool operator ==(Object other) => other is QueueItem && other.location == location && other.track?.id == track?.id;

  @override
  int get hashCode => Object.hash(location, track?.id);
}

/// Honnan szól a sor („Lejátszás innen: Csendes órák · album”).
@immutable
final class PlayingFrom {
  const PlayingFrom(this.name, this.kind, {this.albumId});
  final String name;

  /// `album`, `mappa`, `dalok`, `keresés`, `kezdőlap`.
  final String kind;
  final int? albumId;
}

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
    this.from,
  });

  final List<QueueItem> queue;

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
  final PlayingFrom? from;

  bool get playing => state == PlaybackState.playing;
  bool get hasQueue => queue.isNotEmpty;
  QueueItem? get current => index != null && index! < queue.length ? queue[index!] : null;

  /// A szóló helyi fájl útja (szerverszámnál `null`).
  String? get currentPath => current?.isServer == false ? current!.location : null;
  Duration? get duration {
    final secs = source?.durationSecs;
    return secs == null ? null : Duration(microseconds: (secs * 1e6).round());
  }

  PlayerViewState copyWith({
    List<QueueItem>? queue,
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
    PlayingFrom? Function()? from,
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
        from: from != null ? from() : this.from,
      );
}

final playerProvider = NotifierProvider<PlayerController, PlayerViewState>(PlayerController.new);

/// A lejátszó vezérlése és az események → felületi állapot.
class PlayerController extends Notifier<PlayerViewState> {
  PlaybackEngine? _engine;
  StreamSubscription<EngineEvent>? _events;
  var _noticeId = 0;

  /// A jelenlegi sorból már jelentett számok helye (a szerver „előzményei”).
  final _reported = <int>{};

  @override
  PlayerViewState build() {
    ref.onDispose(_closeEngine);
    _openEngine(ref.read(outputSettingsProvider));
    ref.listen(sessionProvider, (_, next) => _applyAuth(next.value));
    ref.listen(outputSettingsProvider, (prev, next) {
      // A DSD módja csak ASIO-n számít; váltáskor újranyitjuk a kimenetet.
      if (prev?.deviceId != next.deviceId || (next.asio && prev?.nativeDsd != next.nativeDsd)) {
        _switchDevice(next);
      } else if (prev?.hold != next.hold) {
        _engine?.hold = next.hold;
      }
    });
    return const PlayerViewState();
  }

  void _openEngine(OutputSettings settings) {
    final engine =
        ref.read(engineFactoryProvider)(deviceId: settings.deviceId, hold: settings.hold, nativeDsd: settings.nativeDsd);
    _engine = engine;
    _events = engine.events.listen(_onEvent);
    _applyAuth(ref.read(sessionProvider).value);
  }

  /// A szerverről játszott számokhoz a bejelentkezés tokenje.
  void _applyAuth(SessionState? session) {
    _engine?.setServerAuth(session is LoggedIn ? session.token : null);
    // Kijelentkezéskor a szerver számai nem szólhatnak tovább.
    if (session is LoggedOut && state.queue.any((q) => q.isServer)) {
      _engine?.stop();
      _reported.clear();
      state = PlayerViewState(device: state.device, deviceOpen: state.deviceOpen);
    }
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
    engine.load([for (final q in s.queue) q.location], start: index);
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
        _maybeReport(e.index);
      case StateChanged():
        state = state.copyWith(state: e.state, outputError: e.state == PlaybackState.playing ? () => null : null);
      case DeviceOpened():
        state = state.copyWith(device: () => e.device, output: () => e.output, deviceOpen: true, outputError: () => null);
      case DeviceReleased():
        state = state.copyWith(deviceOpen: false);
      case TrackFailed():
        final item = e.index < state.queue.length ? state.queue[e.index] : null;
        _notify('Nem játszható: ${item?.track?.title ?? _name(e.path)} – ${e.message}');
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
    final items = [for (final f in files) QueueItem.file(f)];
    if (append && state.hasQueue) {
      _append(items);
    } else {
      _load(items, 0, from: null);
    }
  }

  /// Szerverszámok lejátszása a [start]-adiktól (új sor).
  void playTracks(List<api.Track> tracks, {int start = 0, PlayingFrom? from}) {
    if (tracks.isEmpty) return;
    _load(_serverItems(tracks), start.clamp(0, tracks.length - 1), from: from);
  }

  /// Szerverszámok a sor végére (ha nincs sor, lejátszás).
  void appendTracks(List<api.Track> tracks) {
    if (tracks.isEmpty) return;
    if (!state.hasQueue) {
      playTracks(tracks);
      return;
    }
    _append(_serverItems(tracks));
  }

  List<QueueItem> _serverItems(List<api.Track> tracks) {
    final session = ref.read(sessionProvider).value;
    if (session is! LoggedIn) return const [];
    final client = session.client;
    final format = isHomeNetwork(client.baseUrl) ? null : ref.read(streamQualityProvider).format;
    return [for (final t in tracks) QueueItem.server(client.streamUri(t.id, format: format).toString(), t)];
  }

  void _load(List<QueueItem> items, int start, {required PlayingFrom? from}) {
    final engine = _engine;
    if (engine == null || items.isEmpty) return;
    _reported.clear();
    engine.load([for (final q in items) q.location], start: start);
    state = state.copyWith(
      queue: items,
      index: () => start,
      position: Duration.zero,
      source: () => null,
      verdict: () => null,
      outputError: () => null,
      from: () => from,
    );
  }

  void _append(List<QueueItem> items) {
    final engine = _engine;
    if (engine == null || items.isEmpty) return;
    engine.append([for (final q in items) q.location]);
    state = state.copyWith(queue: [...state.queue, ...items]);
    _notify(items.length == 1 ? '1 szám a sor végére került.' : '${items.length} szám a sor végére került.');
  }

  /// Egy szerverszám „meghallgatva”, ha legalább a fele (de 30 mp-nél nem több) szólt.
  void _maybeReport(int index) {
    if (_reported.contains(index) || index >= state.queue.length) return;
    final track = state.queue[index].track;
    if (track == null) return;
    final total = track.duration ?? state.duration;
    var threshold = const Duration(seconds: 30);
    if (total != null && total ~/ 2 < threshold) threshold = total ~/ 2;
    if (state.position < threshold) return;
    _reported.add(index);
    final session = ref.read(sessionProvider).value;
    if (session is! LoggedIn) return;
    unawaited(session.client.reportPlay(track.id, playedMs: state.position.inMilliseconds).then((_) {}, onError: (_) {}));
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
