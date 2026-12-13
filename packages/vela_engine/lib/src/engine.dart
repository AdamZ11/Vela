import 'dart:async';

import 'events.dart';
import 'rust/api/library.dart' as lib;
import 'rust/api/player.dart';
import 'rust/frb_generated.dart';

/// Meddig tartsa meg a lejátszó a DAC-ot szünetben vagy a sor végén.
sealed class HoldPolicy {
  const HoldPolicy();

  /// Azonnal elengedi: más programok rögtön használhatják.
  const factory HoldPolicy.releaseImmediately() = _Release;

  /// Ennyi ideig csendet küld (azonnali folytatás), utána elengedi.
  const factory HoldPolicy.forDuration(Duration d) = HoldFor;

  /// Amíg a lejátszó fut, megtartja.
  const factory HoldPolicy.forever() = _Forever;

  /// Ezredmásodpercben a motornak: negatív = örökre, 0 = azonnal.
  int get millis;

  static HoldPolicy fromMillis(int ms) => switch (ms) {
        < 0 => const HoldPolicy.forever(),
        0 => const HoldPolicy.releaseImmediately(),
        _ => HoldPolicy.forDuration(Duration(milliseconds: ms)),
      };

  @override
  bool operator ==(Object other) => other is HoldPolicy && other.millis == millis;

  @override
  int get hashCode => millis.hashCode;
}

final class _Release extends HoldPolicy {
  const _Release();
  @override
  int get millis => 0;
}

final class HoldFor extends HoldPolicy {
  const HoldFor(this.duration);
  final Duration duration;
  @override
  int get millis => duration.inMilliseconds;
}

final class _Forever extends HoldPolicy {
  const _Forever();
  @override
  int get millis => -1;
}

/// A lejátszó, ahogy a felület látja. A valódi a [RustPlaybackEngine]; teszthez helyettesíthető.
abstract interface class PlaybackEngine {
  Stream<EngineEvent> get events;

  /// Új lejátszási sor; a [start]-adik számtól azonnal játszik. Egy elem helyi fájl útja
  /// vagy a szerver stream címe (`http://…/api/tracks/{id}/stream`).
  void load(List<String> paths, {int start = 0});
  void append(List<String> paths);

  /// A sor [after] utáni részének cseréje (a „Következik” szerkesztése: következőként,
  /// eltávolítás, átrendezés, keverés, ürítés). A szóló szám nem szakad meg.
  void setUpcoming(int after, List<String> paths);
  void play();
  void pause();
  void togglePause();
  void seek(Duration position);
  void seekRelative(Duration delta);
  void next();

  /// Az előző szám; ha a jelenlegiben 3 mp-nél tovább jár, annak az elejére.
  void previous();
  void jump(int index);
  void stop();
  set hold(HoldPolicy policy);

  /// Az Automix-átmenetek (az eddigieket lecseréli; üres lista: nincs Automix).
  void setTransitions(List<AutomixTransition> transitions);

  /// A szerverről játszott számokhoz: a bejelentkezés tokenje és az ideiglenes letöltések
  /// mappája. A következő megnyitásoktól érvényes.
  void setServerAuth(String? token, {String? cacheDir});

  /// Leállítja a lejátszót és elengedi az eszközt.
  Future<void> dispose();
}

/// A fájlokhoz és eszközökhöz tartozó műveletek (teszthez helyettesíthető).
abstract interface class MediaLibrary {
  Future<List<String>> collectAudioFiles(List<String> paths);
  Future<lib.TrackMeta> readTrack(String path);

  /// A WASAPI-eszközök, utánuk az ASIO-meghajtók ([lib.AudioDevice.asio]).
  Future<List<lib.AudioDevice>> listDevices();

  /// Egy kimenet fajtája és képessége (felismert DAC?). Lassú: eszközönként egyszer kérd.
  Future<lib.DeviceProfile> deviceProfile(String device);

  /// A kimenet hardveres hangereje (0–1); `null`: a DAC gombjával állítható.
  Future<double?> deviceVolume(String? device);

  /// A kimenet (DAC) adatlapja: címke–érték sorok magyarul. Lassú: egyszer kérd.
  Future<List<lib.DacInfoRow>> dacInfo(String? device);

  /// A hardveres hangerő beállítása; a jel bit-perfect marad.
  Future<void> setDeviceVolume(String? device, double level);

  /// Az ASIO befordult-e ebbe a buildbe (az ASIO SDK-val készült-e).
  bool get asioAvailable;
}

/// A Rust hangmotor betöltése; az app indulásakor egyszer kell.
Future<void> initVelaEngine() => RustLib.init();

/// A valódi lejátszó: a Rust motor WASAPI kizárólagos vagy ASIO kimenettel.
final class RustPlaybackEngine implements PlaybackEngine {
  RustPlaybackEngine._(this._player) : events = _player.events().map(EngineEvent.fromRust).asBroadcastStream();

  /// Lejátszó a megadott eszközön (azonosító; `null`: a Windows alapértelmezettje;
  /// `asio:<név>`: ASIO-meghajtó). [nativeDsd]: ASIO-n a DSD natívan menjen, ha a meghajtó
  /// tudja (különben DoP).
  factory RustPlaybackEngine.open({
    String? deviceId,
    HoldPolicy hold = const HoldPolicy.forDuration(Duration(seconds: 30)),
    bool nativeDsd = true,
  }) =>
      RustPlaybackEngine._(VelaPlayer.open(device: deviceId, holdMs: hold.millis, nativeDsd: nativeDsd));

  final VelaPlayer _player;

  @override
  final Stream<EngineEvent> events;

  @override
  void load(List<String> paths, {int start = 0}) => _player.load(paths: paths, start: start);
  @override
  void append(List<String> paths) => _player.append(paths: paths);
  @override
  void setUpcoming(int after, List<String> paths) => _player.setUpcoming(after: after, paths: paths);
  @override
  void play() => _player.play();
  @override
  void pause() => _player.pause();
  @override
  void togglePause() => _player.togglePause();
  @override
  void seek(Duration position) => _player.seek(secs: position.inMicroseconds / 1e6);
  @override
  void seekRelative(Duration delta) => _player.seekRelative(deltaSecs: delta.inMicroseconds / 1e6);
  @override
  void next() => _player.next();
  @override
  void previous() => _player.previous();
  @override
  void jump(int index) => _player.jump(index: index);
  @override
  void stop() => _player.stop();

  @override
  void setTransitions(List<AutomixTransition> transitions) => _player.setTransitions(transitions: transitions);
  @override
  set hold(HoldPolicy policy) => _player.setHoldMs(holdMs: policy.millis);
  @override
  void setServerAuth(String? token, {String? cacheDir}) => _player.setHttpAuth(token: token, cacheDir: cacheDir);

  @override
  Future<void> dispose() async => _player.dispose();
}

/// A valódi fájl- és eszközkezelés a Rust motorral.
final class RustMediaLibrary implements MediaLibrary {
  const RustMediaLibrary();

  @override
  Future<List<String>> collectAudioFiles(List<String> paths) => lib.collectAudioFiles(paths: paths);
  @override
  Future<lib.TrackMeta> readTrack(String path) => lib.readTrack(path: path);
  @override
  Future<List<lib.AudioDevice>> listDevices() => lib.listDevices();
  @override
  Future<lib.DeviceProfile> deviceProfile(String device) => lib.deviceProfile(device: device);
  @override
  Future<double?> deviceVolume(String? device) => lib.deviceVolume(device: device);
  @override
  Future<List<lib.DacInfoRow>> dacInfo(String? device) => lib.dacInfo(device: device);
  @override
  Future<void> setDeviceVolume(String? device, double level) => lib.setDeviceVolume(device: device, level: level);
  @override
  bool get asioAvailable => lib.asioAvailable();
}
