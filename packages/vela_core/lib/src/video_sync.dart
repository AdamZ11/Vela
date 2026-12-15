/// A videó képe a Vela-motor hangjához igazodik: a videólejátszó némítva fut, és a motor
/// pozíciójához tér vissza (kis eltérésnél a sebességgel, nagynál ugrással).
library;

import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:video_player/video_player.dart';

import 'player_controller.dart';

/// Ennyi eltérés még nem számít (a szem nem látja).
const _tolerance = Duration(milliseconds: 45);

/// Ennél nagyobb eltérésnél ugrik, kisebbnél gyorsít vagy lassít.
const _jump = Duration(milliseconds: 400);

/// A némított kép lejátszója, amit a [VideoSync] vezérel: Androidon a rendszeré
/// ([VideoPlayerSurface]), Windowson a libmpv-s (az app-ban).
abstract class VideoSurface {
  bool get isReady;
  bool get isPlaying;
  Duration get position;
  Future<void> play();
  Future<void> pause();
  Future<void> seekTo(Duration to);
  Future<void> setSpeed(double speed);
}

/// A `video_player` vezérlője [VideoSurface]-ként.
class VideoPlayerSurface implements VideoSurface {
  VideoPlayerSurface(this.controller);
  final VideoPlayerController controller;
  @override
  bool get isReady => controller.value.isInitialized;
  @override
  bool get isPlaying => controller.value.isPlaying;
  @override
  Duration get position => controller.value.position;
  @override
  Future<void> play() => controller.play();
  @override
  Future<void> pause() => controller.pause();
  @override
  Future<void> seekTo(Duration to) => controller.seekTo(to);
  @override
  Future<void> setSpeed(double speed) => controller.setPlaybackSpeed(speed);
}

/// A kép igazítása a hanghoz, amíg a [videoId] hangsávja szól a motoron.
class VideoSync {
  VideoSync({required this.ref, required this.controller, required this.videoId}) {
    _timer = Timer.periodic(const Duration(milliseconds: 200), (_) => _tick());
    _sub = ref.listenManual(playerProvider, (_, s) => _onPlayer(s), fireImmediately: true);
  }

  final WidgetRef ref;
  final VideoSurface controller;
  final int videoId;
  late final Timer _timer;
  late final ProviderSubscription<PlayerViewState> _sub;

  /// A motor legutóbb jelentett helye és mikor jött (a kettő között továbbszámolunk).
  Duration _audio = Duration.zero;
  DateTime _audioAt = DateTime.now();
  bool _playing = false;
  bool _mine = false;
  double _speed = 1;
  DateTime? _seekedAt;
  bool _disposed = false;
  bool _suspended = false;

  /// Felfüggesztve (az app a háttérben van): a kép áll, a hang a motoron szól tovább.
  /// Visszatéréskor a kép a hang helyére ugrik.
  bool get suspended => _suspended;
  set suspended(bool value) {
    if (value == _suspended) return;
    _suspended = value;
    if (value) {
      if (controller.isReady && controller.isPlaying) unawaited(controller.pause());
    } else {
      _seekedAt = null;
      unawaited(_tick());
    }
  }

  void _onPlayer(PlayerViewState s) {
    _mine = s.current?.video?.id == videoId;
    if (s.position != _audio) {
      _audio = s.position;
      _audioAt = DateTime.now();
    }
    _playing = _mine && s.playing;
    _tick();
  }

  /// A hang becsült helye most.
  Duration get audioNow => _playing ? _audio + DateTime.now().difference(_audioAt) : _audio;

  Future<void> _tick() async {
    if (_disposed || !controller.isReady) return;
    final v = controller;
    if (_suspended) return;
    if (!_mine) {
      if (v.isPlaying) await controller.pause();
      return;
    }
    final target = audioNow;
    if (!_playing) {
      if (v.isPlaying) await controller.pause();
      // Szünetben a kép a hang helyén álljon (tekerés után is).
      if ((v.position - target).abs() > _jump && !_recentlySeeked) await _seek(target);
      return;
    }
    if (!v.isPlaying) await controller.play();
    if (_recentlySeeked) return;
    final drift = v.position - target;
    if (drift.abs() > _jump) {
      await _seek(target + const Duration(milliseconds: 120));
      await _setSpeed(1);
    } else if (drift.abs() > _tolerance) {
      // A kép előrébb jár: lassít; lemaradt: gyorsít.
      await _setSpeed(drift.isNegative ? 1.06 : 0.94);
    } else {
      await _setSpeed(1);
    }
  }

  bool get _recentlySeeked => _seekedAt != null && DateTime.now().difference(_seekedAt!) < const Duration(milliseconds: 900);

  Future<void> _seek(Duration to) async {
    _seekedAt = DateTime.now();
    await controller.seekTo(to < Duration.zero ? Duration.zero : to);
  }

  Future<void> _setSpeed(double speed) async {
    if (speed == _speed) return;
    _speed = speed;
    try {
      await controller.setSpeed(speed);
    } catch (_) {
      // Nem minden lejátszó tud sebességet: marad az ugrás.
    }
  }

  void dispose() {
    _disposed = true;
    _timer.cancel();
    _sub.close();
  }
}
