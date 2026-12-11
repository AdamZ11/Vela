import 'dart:async';

import 'package:vela/src/settings.dart';
import 'package:vela_engine/vela_engine.dart';

/// Álmotor: a hívásokat feljegyzi, az eseményeket a teszt küldi.
class FakeEngine implements PlaybackEngine {
  FakeEngine({this.deviceId, required HoldPolicy hold}) : holdPolicy = hold;

  final String? deviceId;
  HoldPolicy holdPolicy;
  final calls = <String>[];
  final _events = StreamController<EngineEvent>.broadcast();
  bool disposed = false;

  void emit(EngineEvent e) => _events.add(e);

  @override
  Stream<EngineEvent> get events => _events.stream;
  @override
  void load(List<String> paths, {int start = 0}) => calls.add('load ${paths.length} $start');
  @override
  void append(List<String> paths) => calls.add('append ${paths.length}');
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
  FakeLibrary(this.tracks);
  final Map<String, TrackMeta> tracks;

  @override
  Future<List<String>> collectAudioFiles(List<String> paths) async => tracks.keys.toList();
  @override
  Future<TrackMeta> readTrack(String path) async => tracks[path]!;
  @override
  Future<List<AudioDevice>> listDevices() async => const [
        AudioDevice(id: 'spk', name: 'Hangszórók (Realtek)', isDefault: true),
        AudioDevice(id: 'btr', name: 'Hangszórók (FiiO BTR17)', isDefault: false),
      ];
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
}
