/// A rendszer médiavezérlői: értesítés, lezárt képernyő, fejhallgató- és Bluetooth-gombok
/// (audio_service), és a hangfókusz (audio_session): hívásnál, más app hangjánál vagy a
/// fejhallgató kihúzásakor szünet.
library;

import 'dart:async';

import 'package:audio_service/audio_service.dart';
import 'package:audio_session/audio_session.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:vela_api/vela_api.dart' show VideoDetails;
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart' as ve;

import 'now/signal_sheet.dart' show dacVolumeProvider;

/// A médiaszolgáltatás indítása; a lejátszót a [container]-ből éri el.
Future<void> startMediaSession(ProviderContainer container) async {
  final handler = await AudioService.init(
    builder: () => VelaAudioHandler(container),
    config: const AudioServiceConfig(
      androidNotificationChannelId: 'hu.vela.app.lejatszas',
      androidNotificationChannelName: 'Lejátszás',
      androidNotificationIcon: 'drawable/ic_stat_vela',
      androidNotificationOngoing: false,
      androidStopForegroundOnPause: true,
    ),
  );
  await handler.attachFocus();
}

class VelaAudioHandler extends BaseAudioHandler with SeekHandler {
  VelaAudioHandler(this._container) {
    _sub = _container.listen<PlayerViewState>(playerProvider, (_, s) => _publish(s), fireImmediately: true);
    _volumeSub = _container.listen<AsyncValue<double?>>(dacVolumeProvider, (_, v) => _publishVolume(v.value), fireImmediately: true);
  }

  /// A DAC hardveres hangereje, amíg a Vela saját USB-meghajtóján szól. Ilyenkor a lejátszás
  /// „távoli” hangerőt jelent a rendszernek: a telefon hangerőgombjai, a DAC saját gombjai
  /// (USB-n hangerő-gombnyomást küldenek) és a rendszer hangerő-csúszkája a DAC hangerejét
  /// állítják, a jel bit-perfect marad.
  late final ProviderSubscription<AsyncValue<double?>> _volumeSub;
  double? _dacVolume;

  /// A hangerő lépései a rendszer csúszkáján.
  static const _volumeSteps = 50;

  void _publishVolume(double? v) {
    final was = _dacVolume;
    _dacVolume = v;
    if (v == null) {
      if (was != null) androidPlaybackInfo.add(LocalAndroidPlaybackInfo());
      return;
    }
    androidPlaybackInfo.add(RemoteAndroidPlaybackInfo(
      volumeControlType: AndroidVolumeControlType.absolute,
      maxVolume: _volumeSteps,
      volume: (v.clamp(0.0, 1.0) * _volumeSteps).round(),
    ));
  }

  void _setDacVolume(double v) {
    final level = v.clamp(0.0, 1.0);
    _publishVolume(level);
    final id = _container.read(outputSettingsProvider).deviceId;
    unawaited(_container.read(mediaLibraryProvider).setDeviceVolume(id, level).catchError((Object _) {}));
  }

  @override
  Future<void> androidSetRemoteVolume(int volumeIndex) async => _setDacVolume(volumeIndex / _volumeSteps);

  @override
  Future<void> androidAdjustRemoteVolume(AndroidVolumeDirection direction) async {
    final v = _dacVolume;
    if (v == null || direction.index == 0) return;
    final step = (v * _volumeSteps).round() + direction.index;
    _setDacVolume(step / _volumeSteps);
  }

  final ProviderContainer _container;
  late final ProviderSubscription<PlayerViewState> _sub;
  AudioSession? _session;

  /// Egy átmeneti megszakítás (pl. hívás) előtt szólt-e: a végén folytatja.
  bool _resumeAfterInterruption = false;
  String? _lastItemKey;

  /// A legutóbb küldött állapot: a rendszer maga lépteti a pozíciót, ezért csak változáskor
  /// (és tekerés után) küldünk újat.
  ({bool playing, AudioProcessingState processing, int? index})? _lastState;
  Duration _lastPosition = Duration.zero;
  DateTime _lastAt = DateTime.now();

  PlayerController get _player => _container.read(playerProvider.notifier);

  Future<void> attachFocus() async {
    final session = await AudioSession.instance;
    await session.configure(const AudioSessionConfiguration.music());
    _session = session;
    session.interruptionEventStream.listen((e) {
      if (e.begin) {
        if (e.type == AudioInterruptionType.duck) return;
        _resumeAfterInterruption = _container.read(playerProvider).playing && e.type == AudioInterruptionType.pause;
        _player.pause();
      } else if (_resumeAfterInterruption) {
        _resumeAfterInterruption = false;
        _player.play();
      }
    });
    session.becomingNoisyEventStream.listen((_) => _player.pause());
  }

  int? _videoId;
  ProviderSubscription<AsyncValue<VideoDetails>>? _videoSub;

  void _publish(PlayerViewState s) {
    if (s.playing) unawaited(_session?.setActive(true));
    final item = s.current;
    final video = item?.video;
    // A videó adatai (a fejezetek) a koncert számainak címéhez: amíg szól, betöltve tartjuk.
    if (video?.id != _videoId) {
      _videoSub?.close();
      _videoId = video?.id;
      _videoSub = video == null ? null : _container.listen(videoDetailsProvider(video.id), (_, _) => _publish(_container.read(playerProvider)));
    }
    final chapter = video == null ? -1 : (_container.read(videoDetailsProvider(video.id)).value?.chapterAt(s.position) ?? -1);
    final key = item == null ? null : '${item.location}#${s.index}#$chapter';
    if (key != _lastItemKey) {
      _lastItemKey = key;
      mediaItem.add(item == null ? null : _mediaItem(item, s));
    } else if (item != null && mediaItem.value?.duration == null && s.duration != null) {
      mediaItem.add(mediaItem.value!.copyWith(duration: s.duration));
    }
    final processing = switch (s.state) {
      _ when !s.hasQueue => AudioProcessingState.idle,
      ve.PlaybackState.ended => AudioProcessingState.completed,
      ve.PlaybackState.stopped => AudioProcessingState.idle,
      _ => AudioProcessingState.ready,
    };
    final state = (playing: s.playing, processing: processing, index: s.index);
    final now = DateTime.now();
    final expected = _lastPosition + (_lastState?.playing ?? false ? now.difference(_lastAt) : Duration.zero);
    final jumped = (s.position - expected).abs() > const Duration(milliseconds: 1500);
    if (state == _lastState && !jumped) return;
    _lastState = state;
    _lastPosition = s.position;
    _lastAt = now;
    playbackState.add(PlaybackState(
      controls: [
        MediaControl.skipToPrevious,
        if (s.playing) MediaControl.pause else MediaControl.play,
        MediaControl.skipToNext,
      ],
      systemActions: const {MediaAction.seek, MediaAction.seekForward, MediaAction.seekBackward},
      androidCompactActionIndices: const [0, 1, 2],
      processingState: processing,
      playing: s.playing,
      updatePosition: s.position,
      queueIndex: s.index,
    ));
  }

  MediaItem _mediaItem(QueueItem item, PlayerViewState s) {
    final t = item.track;
    final session = _container.read(sessionProvider).value;
    final cover = t?.cover;
    // Videónál a koncert épp szóló száma a cím (P2: zárolt képernyőn, értesítésben).
    final video = item.video;
    final details = video == null ? null : _container.read(videoDetailsProvider(video.id)).value;
    final chapter = details == null ? -1 : details.chapterAt(s.position);
    if (video != null && chapter >= 0) {
      return MediaItem(
        id: '${item.location}#$chapter',
        title: details!.chapters[chapter].title,
        artist: video.artist,
        album: video.title,
        duration: t?.duration ?? s.duration,
        artUri: cover != null && session is LoggedIn ? session.client.coverUri(cover, size: 512) : null,
      );
    }
    return MediaItem(
      id: item.location,
      title: t?.title ?? trackTitle(item.location, null),
      artist: t?.shownArtist,
      album: t?.albumTitle,
      duration: t?.duration ?? s.duration,
      artUri: cover != null && session is LoggedIn ? session.client.coverUri(cover, size: 512) : null,
    );
  }

  @override
  Future<void> play() async => _player.play();

  @override
  Future<void> pause() async => _player.pause();

  @override
  Future<void> stop() async {
    _player.pause();
    await super.stop();
  }

  @override
  Future<void> skipToNext() async => _player.next();

  @override
  Future<void> skipToPrevious() async => _player.previous();

  @override
  Future<void> seek(Duration position) async => _player.seek(position);

  @override
  Future<void> onTaskRemoved() async {
    // Az app bezárásakor (a legutóbbiakból elhúzva) a lejátszás is leáll.
    _player.pause();
    _sub.close();
    _volumeSub.close();
    await super.stop();
  }
}
