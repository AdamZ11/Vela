/// A videó képe Windowson libmpv-vel (media_kit; LGPL-es build, DLL-ként töltődik be).
/// A Media Foundation nem nyitja meg a FLAC-hangú MKV-t; az mpv minden gyakori formátumot
/// visz, HEVC-t is bővítmény nélkül. A hangsávot ki sem nyitja (`aid=no`): a Vela-motor szól.
library;

import 'dart:async';

import 'package:media_kit/media_kit.dart';
import 'package:media_kit_video/media_kit_video.dart';
import 'package:vela_core/vela_core.dart';

class MpvVideo implements VideoSurface {
  MpvVideo._(this.player, this.view);

  final Player player;
  final VideoController view;
  bool _disposed = false;

  /// Megnyitja a videót szünetben; hibánál vagy ha 25 mp alatt sem lesz kép, kivételt dob.
  static Future<MpvVideo> open(Uri uri, Map<String, String> headers) async {
    final player = Player(configuration: const PlayerConfiguration(title: 'Vela', logLevel: MPVLogLevel.warn));
    try {
      final native = player.platform;
      if (native is NativePlayer) {
        await native.setProperty('aid', 'no');
        await native.setProperty('sid', 'no');
      }
      await player.setVolume(0);
      final view = VideoController(player);
      final ready = Completer<void>();
      final subs = [
        player.stream.error.listen((e) {
          if (!ready.isCompleted) ready.completeError(StateError(e));
        }),
        player.stream.width.listen((w) {
          if ((w ?? 0) > 0 && !ready.isCompleted) ready.complete();
        }),
      ];
      try {
        await player.open(Media(uri.toString(), httpHeaders: headers), play: false);
        await ready.future.timeout(const Duration(seconds: 25));
      } finally {
        for (final s in subs) {
          await s.cancel();
        }
      }
      return MpvVideo._(player, view);
    } catch (_) {
      await player.dispose();
      rethrow;
    }
  }

  double get aspectRatio {
    final w = player.state.width ?? 16, h = player.state.height ?? 9;
    return h == 0 ? 16 / 9 : w / h;
  }

  @override
  bool get isReady => !_disposed;
  @override
  bool get isPlaying => player.state.playing;
  @override
  Duration get position => player.state.position;
  @override
  Future<void> play() => player.play();
  @override
  Future<void> pause() => player.pause();
  @override
  Future<void> seekTo(Duration to) => player.seek(to);
  @override
  Future<void> setSpeed(double speed) => player.setRate(speed);

  Future<void> dispose() {
    _disposed = true;
    return player.dispose();
  }
}
