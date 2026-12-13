/// Teszthez: hamis motor, szerver és munkamenet (a két app widget-tesztjei használják).
library;

import 'dart:async';
import 'dart:convert';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:vela_api/vela_api.dart' as api;
import 'package:vela_engine/vela_engine.dart';

import 'vela_core.dart';

/// Álmotor: a hívásokat feljegyzi, az eseményeket a teszt küldi.
class FakeEngine implements PlaybackEngine {
  FakeEngine({this.deviceId, required HoldPolicy hold, this.nativeDsd = true}) : holdPolicy = hold;

  final String? deviceId;
  final bool nativeDsd;
  HoldPolicy holdPolicy;
  final calls = <String>[];
  final _events = StreamController<EngineEvent>.broadcast();
  bool disposed = false;

  void emit(EngineEvent e) => _events.add(e);

  @override
  Stream<EngineEvent> get events => _events.stream;
  @override
  void load(List<String> paths, {int start = 0}) {
    loaded = paths;
    calls.add('load ${paths.length} $start');
  }

  /// A legutóbb betöltött helyek (fájlok vagy stream-címek).
  List<String> loaded = const [];
  @override
  void append(List<String> paths) => calls.add('append ${paths.length}');
  @override
  void setUpcoming(int after, List<String> paths) {
    upcoming = paths;
    calls.add('setUpcoming $after ${paths.length}');
  }

  /// A legutóbb beállított „következők”.
  List<String> upcoming = const [];
  @override
  void play() => calls.add('play');
  @override
  void pause() => calls.add('pause');
  @override
  void togglePause() => calls.add('togglePause');
  @override
  void seek(Duration position) => calls.add('seek ${position.inSeconds}');
  @override
  void seekRelative(Duration delta) => calls.add('seekRelative ${delta.inSeconds}');
  @override
  void next() => calls.add('next');
  @override
  void previous() => calls.add('previous');
  @override
  void jump(int index) => calls.add('jump $index');
  @override
  void stop() => calls.add('stop');
  @override
  set hold(HoldPolicy policy) => holdPolicy = policy;

  /// A legutóbb beállított Automix-átmenetek.
  List<AutomixTransition> transitions = const [];
  @override
  void setTransitions(List<AutomixTransition> transitions) {
    this.transitions = transitions;
    calls.add('transitions ${transitions.length}');
  }

  String? serverToken;
  @override
  void setServerAuth(String? token, {String? cacheDir}) => serverToken = token;
  @override
  Future<void> dispose() async {
    disposed = true;
    await _events.close();
  }
}

const dsd128 = SourceFormat(codec: 'dsf', label: 'DSD128', sampleRate: 5644800, dsd: true, channels: 2, durationSecs: 367);
const flac2496 = SourceFormat(codec: 'flac', label: 'FLAC 24/96', sampleRate: 96000, bits: 24, dsd: false, channels: 2, durationSecs: 939);

/// Álkönyvtár: a mappák helyett a megadott listát adja, a címkék a [tracks]-ből jönnek.
class FakeLibrary implements MediaLibrary {
  FakeLibrary(this.tracks, {this.asioAvailable = true});
  final Map<String, TrackMeta> tracks;
  @override
  final bool asioAvailable;

  @override
  Future<List<String>> collectAudioFiles(List<String> paths) async => tracks.keys.toList();
  @override
  Future<TrackMeta> readTrack(String path) async => tracks[path]!;
  @override
  Future<List<AudioDevice>> listDevices() async => const [
        AudioDevice(id: 'spk', name: 'Hangszórók (Realtek)', isDefault: true, asio: false),
        AudioDevice(id: 'btr', name: 'Hangszórók (FiiO BTR17)', isDefault: false, asio: false),
        AudioDevice(id: 'asio:FiiO ASIO Driver', name: 'FiiO ASIO Driver', isDefault: false, asio: true),
      ];
  @override
  Future<DeviceProfile> deviceProfile(String device) async => device == 'btr'
      ? const DeviceProfile(kind: 'usb', dac: true, maxRate: 768000, maxBits: 32, dop: true)
      : const DeviceProfile(kind: 'internal', dac: false, maxRate: 192000, maxBits: 24, dop: false);

  /// A hardveres hangerő (`null`: nincs, a DAC gombjával).
  double? volume;
  @override
  Future<double?> deviceVolume(String? device) async => volume;
  @override
  Future<void> setDeviceVolume(String? device, double level) async => volume = level;
  @override
  Future<List<DacInfoRow>> dacInfo(String? device) async => device == 'btr'
      ? const [DacInfoRow(label: 'Eszköz', value: 'FiiO BTR17'), DacInfoRow(label: 'Mintavételek', value: '44,1 · 48 kHz')]
      : const [];
}

TrackMeta meta(String path, {String? title, String? artist, String? album, SourceFormat? format}) => TrackMeta(
      path: path,
      title: title,
      artist: artist,
      album: album,
      format: format,
      fileSize: 53370000,
    );

/// Beállítások tároló nélkül.
class MemorySettings extends OutputSettingsNotifier {
  @override
  OutputSettings build() => const OutputSettings();

  @override
  Future<void> setDevice(String? id) async => state = state.copyWith(deviceId: () => id);

  @override
  Future<void> setHold(HoldPolicy hold) async => state = state.copyWith(hold: hold);

  @override
  Future<void> setNativeDsd(bool native) async => state = state.copyWith(nativeDsd: native);
}

/// Automix-beállítások tároló nélkül.
class MemoryAutomix extends AutomixSettingsNotifier {
  MemoryAutomix([this.initial = const AutomixSettings()]);
  final AutomixSettings initial;

  @override
  AutomixSettings build() => initial;

  @override
  Future<void> setOn(bool on) async => state = AutomixSettings(on: on, length: state.length);

  @override
  Future<void> setLength(int seconds) async => state = AutomixSettings(on: state.on, length: seconds);
}

/// Rögzített munkamenet (a beállítások tárolója nélkül).
class FixedSession extends SessionController {
  FixedSession(this.initial);
  final SessionState initial;

  @override
  Future<SessionState> build() async => initial;

  /// Új munkamenet-állapot (pl. kijelentkezés) a tesztben.
  void emit(SessionState next) => state = AsyncData(next);
}

/// Kapcsolatfigyelő időzítők nélkül.
class QuietMonitor extends ConnectionMonitor {
  @override
  ConnectionStatus build() => const ConnectionStatus();
}

/// Hamis Connect-kapcsolat: a küldött üzeneteket feljegyzi, a szerver üzeneteit a teszt adja.
class FakeConnectChannel implements api.ConnectChannel {
  final sent = <Map<String, Object?>>[];
  final _messages = StreamController<api.ConnectMessage>.broadcast();
  bool closed = false;

  /// Nyitott-e a kapcsolat: ha nem, a küldés nem megy ki (`send` → `false`).
  bool open = true;

  void receive(Map<String, Object?> json) {
    final m = api.ConnectMessage.fromJson(json);
    if (m != null) _messages.add(m);
  }

  /// A küldött üzenetek fajtái sorban.
  List<String> get kinds => [for (final m in sent) m['type'] as String];

  /// Az utolsó adott fajtájú üzenet.
  Map<String, Object?>? last(String type) => sent.lastWhere((m) => m['type'] == type, orElse: () => const {});

  @override
  Stream<api.ConnectMessage> get messages => _messages.stream;
  @override
  bool send(Map<String, Object?> message) {
    if (!open) return false;
    sent.add(message);
    return true;
  }
  @override
  Future<void> close() async {
    closed = true;
    await _messages.close();
  }
}

/// Álszerver: útvonal → JSON (vagy egy függvény, ami a kérésből válaszol). A kéréseket
/// feljegyzi.
class FakeServer {
  FakeServer(this.routes);
  final Map<String, Object? Function(http.Request r)> routes;
  final requests = <http.Request>[];

  late final client = MockClient((r) async {
    requests.add(r);
    final f = routes['${r.method} ${r.url.path}'] ?? routes[r.url.path];
    if (f == null) return _json({'error': {'code': 'not_found', 'message': 'Nincs ilyen: ${r.url.path}'}}, 404);
    final body = f(r);
    if (body is http.Response) return body;
    return _json(body, body == null ? 204 : 200);
  });

  api.VelaClient connect(Uri url, {String? token}) => api.VelaClient(url, token: token, httpClient: client);
}

http.Response _json(Object? body, [int status = 200]) =>
    http.Response.bytes(body == null ? const [] : utf8.encode(jsonEncode(body)), status, headers: {'content-type': 'application/json'});

http.Response jsonResponse(Object? body, [int status = 200]) => _json(body, status);

final serverUrl = Uri.parse('http://vela.local:8080');

const user = api.User(id: 1, username: 'peti', displayName: 'Péter', role: api.Role.listener, mustChangePassword: false);

Map<String, Object?> userJson({bool mustChange = false}) =>
    {'id': 1, 'username': 'peti', 'displayName': 'Péter', 'role': 'listener', 'mustChangePassword': mustChange, 'disabled': false, 'createdAt': '2026-12-01T10:00:00Z'};

Map<String, Object?> loginJson({bool mustChange = false}) => {
      'user': userJson(mustChange: mustChange),
      'session': {'id': 7, 'deviceName': 'Nappali PC', 'current': true, 'kind': 'app', 'userId': 1, 'username': 'peti', 'createdAt': '2026-12-11T10:00:00Z', 'lastSeenAt': '2026-12-11T10:00:00Z'},
      'token': 'tok-1',
    };

Map<String, Object?> albumJson(int id, {String title = 'Fekete tenger', String artist = 'Lidia Mare', String quality = 'dsd', String format = 'DSF DSD128', bool mqa = false, bool explicit = false}) => {
      'id': id,
      'title': title,
      'artist': {'id': 30 + id, 'name': artist},
      'year': 2021,
      'format': format,
      'quality': quality,
      'sampleRate': quality == 'dsd' ? 5644800 : 96000,
      'bits': quality == 'dsd' ? null : 24,
      'channels': 2,
      'dsd': quality == 'dsd',
      'trackCount': 2,
      'durationMs': 683000,
      'versionCount': 1,
      'addedAt': '2026-12-01T10:00:00Z',
      'cover': 'c$id',
      'mqa': mqa,
      'explicit': explicit,
    };

Map<String, Object?> trackJson(int id, {String title = 'Partvonal', int albumId = 1, int no = 1, bool explicit = false}) => {
      'explicit': explicit,
      'id': id,
      'title': title,
      'artist': null,
      'trackNo': no,
      'format': 'DSF DSD128',
      'quality': 'dsd',
      'codec': 'DSD',
      'sampleRate': 5644800,
      'channels': 2,
      'dsd': true,
      'fileSize': 300000000,
      'fileName': '0$no $title.dsf',
      'albumId': albumId,
      'versionId': albumId,
      'albumTitle': 'Fekete tenger',
      'albumArtist': 'Lidia Mare',
      'durationMs': 298000,
      'cover': 'c$albumId',
    };
