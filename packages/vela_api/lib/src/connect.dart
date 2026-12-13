import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'models.dart';

/// Az app fajtája a Connect listában.
enum DevicePlatform {
  windows,
  android;

  static DevicePlatform? parse(Object? s) => switch (s) {
        'windows' => windows,
        'android' => android,
        _ => null,
      };
}

/// Egy eszköz lejátszási állapota, ahogy a lejátszó app jelenti.
final class RemotePlayerState {
  const RemotePlayerState({
    required this.revision,
    required this.index,
    required this.position,
    required this.playing,
    this.shuffle = false,
    this.automix = false,
    this.automixLength = 8,
    this.format,
  });

  /// Melyik sorhoz tartozik.
  final int revision;
  final int? index;

  /// A pozíció a jelentés pillanatában.
  final Duration position;
  final bool playing;
  final bool shuffle;
  final bool automix;
  final double automixLength;

  /// A szóló szám formátuma és a jelút röviden („FLAC 24/96 · Bit-perfect”).
  final String? format;

  factory RemotePlayerState.fromJson(Json j) => RemotePlayerState(
        revision: (j['revision'] as num?)?.toInt() ?? 0,
        index: (j['index'] as num?)?.toInt(),
        position: Duration(milliseconds: (j['positionMs'] as num?)?.toInt() ?? 0),
        playing: j['playing'] as bool? ?? false,
        shuffle: j['shuffle'] as bool? ?? false,
        automix: j['automix'] as bool? ?? false,
        automixLength: (j['automixLength'] as num?)?.toDouble() ?? 8,
        format: j['format'] as String?,
      );

  Json toJson() => {
        'revision': revision,
        'index': index,
        'positionMs': position.inMilliseconds,
        'playing': playing,
        'shuffle': shuffle,
        'automix': automix,
        'automixLength': automixLength,
        'format': format,
      };

  @override
  bool operator ==(Object other) =>
      other is RemotePlayerState &&
      other.revision == revision &&
      other.index == index &&
      other.position == position &&
      other.playing == playing &&
      other.shuffle == shuffle &&
      other.automix == automix &&
      other.automixLength == automixLength &&
      other.format == format;

  @override
  int get hashCode => Object.hash(revision, index, position, playing, shuffle, automix, automixLength, format);
}

/// Egy másik eszköz sorának eleme: a szerver száma, vagy egy helyi fájl neve.
final class RemoteQueueItem {
  const RemoteQueueItem({this.track, this.name});
  final Track? track;
  final String? name;

  factory RemoteQueueItem.fromJson(Json j) => RemoteQueueItem(
        track: j['track'] == null ? null : Track.fromJson(j['track'] as Json),
        name: j['name'] as String?,
      );
}

/// Egy eszköz a Connect listában (az azonosítója az app munkamenetéé).
final class ConnectDevice {
  const ConnectDevice({
    required this.id,
    required this.name,
    this.platform,
    this.output,
    this.online = false,
    this.lastSeenAt,
    this.state,
    this.track,
  });

  final int id;
  final String name;
  final DevicePlatform? platform;

  /// A kimenet, amire szól (pl. „Topping G5 · USB”).
  final String? output;
  final bool online;
  final DateTime? lastSeenAt;
  final RemotePlayerState? state;

  /// A szóló szám.
  final Track? track;

  factory ConnectDevice.fromJson(Json j) => ConnectDevice(
        id: (j['id'] as num).toInt(),
        name: j['name'] as String? ?? '',
        platform: DevicePlatform.parse(j['platform']),
        output: j['output'] as String?,
        online: j['online'] as bool? ?? false,
        lastSeenAt: DateTime.tryParse(j['lastSeenAt'] as String? ?? ''),
        state: j['state'] == null ? null : RemotePlayerState.fromJson(j['state'] as Json),
        track: j['track'] == null ? null : Track.fromJson(j['track'] as Json),
      );
}

/// A saját eszközök (`GET /api/connect/devices`).
final class ConnectDevices {
  const ConnectDevices({required this.enabled, required this.devices, this.active});
  final bool enabled;
  final List<ConnectDevice> devices;

  /// A most szóló eszköz.
  final int? active;

  factory ConnectDevices.fromJson(Json j) => ConnectDevices(
        enabled: j['enabled'] as bool? ?? false,
        devices: _devices(j['devices']),
        active: (j['active'] as num?)?.toInt(),
      );
}

List<ConnectDevice> _devices(Object? list) => [for (final d in (list as List? ?? const [])) ConnectDevice.fromJson(d as Json)];

/// Parancs egy lejátszó eszköznek. A [move] helyei a „Következik” listán belül értendők, a
/// [remove] helye a sorban.
final class ConnectCommand {
  const ConnectCommand._(this.action, {this.index, this.position, this.tracks = const [], this.start, this.from, this.to, this.on, this.length});

  const ConnectCommand.play() : this._('play');
  const ConnectCommand.pause() : this._('pause');
  const ConnectCommand.stop() : this._('stop');
  const ConnectCommand.next() : this._('next');
  const ConnectCommand.previous() : this._('previous');
  const ConnectCommand.jump(int index) : this._('jump', index: index);
  const ConnectCommand.seek(Duration position) : this._('seek', position: position);
  const ConnectCommand.load(List<int> tracks, {int start = 0}) : this._('load', tracks: tracks, start: start);
  const ConnectCommand.append(List<int> tracks) : this._('append', tracks: tracks);
  const ConnectCommand.playNext(List<int> tracks) : this._('playNext', tracks: tracks);
  const ConnectCommand.move(int from, int to) : this._('move', from: from, to: to);
  const ConnectCommand.remove(int index) : this._('remove', index: index);
  const ConnectCommand.clear() : this._('clear');
  const ConnectCommand.shuffle(bool on) : this._('shuffle', on: on);
  const ConnectCommand.automix(bool on, {double? length}) : this._('automix', on: on, length: length);

  final String action;
  final int? index;
  final Duration? position;
  final List<int> tracks;
  final int? start;
  final int? from;
  final int? to;
  final bool? on;
  final double? length;

  factory ConnectCommand.fromJson(Json j) => ConnectCommand._(
        j['action'] as String? ?? '',
        index: (j['index'] as num?)?.toInt(),
        position: j['positionMs'] == null ? null : Duration(milliseconds: (j['positionMs'] as num).toInt()),
        tracks: [for (final t in (j['tracks'] as List? ?? const [])) (t as num).toInt()],
        start: (j['start'] as num?)?.toInt(),
        from: (j['from'] as num?)?.toInt(),
        to: (j['to'] as num?)?.toInt(),
        on: j['on'] as bool?,
        length: (j['length'] as num?)?.toDouble(),
      );

  Json toJson() => {
        'action': action,
        if (index != null) 'index': index,
        if (position != null) 'positionMs': position!.inMilliseconds,
        if (action == 'load' || action == 'append' || action == 'playNext') 'tracks': tracks,
        if (start != null) 'start': start,
        if (from != null) 'from': from,
        if (to != null) 'to': to,
        if (on != null) 'on': on,
        if (length != null) 'length': length,
      };

  @override
  String toString() => 'ConnectCommand(${toJson()})';
}

/// A szerver üzenetei a Connect-kapcsolaton.
sealed class ConnectMessage {
  const ConnectMessage();

  /// `null`: ismeretlen üzenet (újabb szerver), kimarad.
  static ConnectMessage? fromJson(Json j) => switch (j['type']) {
        'welcome' => ConnectWelcome(
            device: (j['device'] as num).toInt(),
            devices: _devices(j['devices']),
            active: (j['active'] as num?)?.toInt(),
          ),
        'devices' => ConnectDevicesChanged(devices: _devices(j['devices']), active: (j['active'] as num?)?.toInt()),
        'state' => RemoteStateChanged(device: (j['device'] as num).toInt(), state: RemotePlayerState.fromJson(j['state'] as Json)),
        'queue' => RemoteQueueChanged(
            device: (j['device'] as num).toInt(),
            revision: (j['revision'] as num?)?.toInt() ?? 0,
            items: [for (final i in (j['items'] as List? ?? const [])) RemoteQueueItem.fromJson(i as Json)],
          ),
        'command' => RemoteCommandReceived(
            from: (j['from'] as num?)?.toInt(),
            command: ConnectCommand.fromJson(j['command'] as Json),
            tracks: [for (final t in (j['tracks'] as List? ?? const [])) Track.fromJson(t as Json)],
          ),
        'takeover' => TakeoverReceived(
            from: (j['from'] as num).toInt(),
            tracks: [for (final t in (j['tracks'] as List? ?? const [])) Track.fromJson(t as Json)],
            index: (j['index'] as num?)?.toInt() ?? 0,
            position: Duration(milliseconds: (j['positionMs'] as num?)?.toInt() ?? 0),
            playing: j['playing'] as bool? ?? false,
            shuffle: j['shuffle'] as bool? ?? false,
            automix: j['automix'] as bool? ?? false,
            automixLength: (j['automixLength'] as num?)?.toDouble() ?? 8,
          ),
        'released' => ReleasedReceived(to: (j['to'] as num).toInt()),
        'error' => ConnectFailure(code: j['code'] as String? ?? '', message: j['message'] as String? ?? ''),
        _ => null,
      };
}

/// Kapcsolódás után: az app saját azonosítója és a felhasználó eszközei.
final class ConnectWelcome extends ConnectMessage {
  const ConnectWelcome({required this.device, required this.devices, this.active});
  final int device;
  final List<ConnectDevice> devices;
  final int? active;
}

/// Változott az eszközök listája vagy a most szóló eszköz.
final class ConnectDevicesChanged extends ConnectMessage {
  const ConnectDevicesChanged({required this.devices, this.active});
  final List<ConnectDevice> devices;
  final int? active;
}

final class RemoteStateChanged extends ConnectMessage {
  const RemoteStateChanged({required this.device, required this.state});
  final int device;
  final RemotePlayerState state;
}

final class RemoteQueueChanged extends ConnectMessage {
  const RemoteQueueChanged({required this.device, required this.revision, required this.items});
  final int device;
  final int revision;
  final List<RemoteQueueItem> items;
}

/// Parancs ennek az eszköznek; a [tracks] a parancs számai (`load`, `append`, `playNext`).
final class RemoteCommandReceived extends ConnectMessage {
  const RemoteCommandReceived({this.from, required this.command, this.tracks = const []});
  final int? from;
  final ConnectCommand command;
  final List<Track> tracks;
}

/// Átvétel: ezt a sort kell folytatni ettől a ponttól.
final class TakeoverReceived extends ConnectMessage {
  const TakeoverReceived({
    required this.from,
    required this.tracks,
    required this.index,
    required this.position,
    required this.playing,
    this.shuffle = false,
    this.automix = false,
    this.automixLength = 8,
  });
  final int from;
  final List<Track> tracks;
  final int index;
  final Duration position;
  final bool playing;
  final bool shuffle;
  final bool automix;
  final double automixLength;
}

/// Átadás után: a lejátszás a [to] eszközön folytatódik.
final class ReleasedReceived extends ConnectMessage {
  const ReleasedReceived({required this.to});
  final int to;
}

final class ConnectFailure extends ConnectMessage {
  const ConnectFailure({required this.code, required this.message});
  final String code;
  final String message;
}

/// A Connect-kapcsolat (a tesztben hamisítható).
abstract interface class ConnectChannel {
  /// A szerver üzenetei; a kapcsolat bontásakor lezárul.
  Stream<ConnectMessage> get messages;

  /// Elküldi az üzenetet; `false`, ha a kapcsolat már nem nyitott (az üzenet nem ment ki).
  bool send(Json message);
  Future<void> close();
}

/// WebSocket-kapcsolat a szerver `/api/connect` végpontjához.
final class WebSocketConnectChannel implements ConnectChannel {
  WebSocketConnectChannel._(this._socket);

  final WebSocket _socket;

  static Future<WebSocketConnectChannel> open(Uri baseUrl, String token, {String? userAgent}) async {
    final url = baseUrl.replace(scheme: baseUrl.scheme == 'https' ? 'wss' : 'ws', path: '/api/connect');
    final pending = WebSocket.connect(url.toString(), headers: {
      'authorization': 'Bearer $token',
      'user-agent': ?userAgent,
    });
    final WebSocket socket;
    try {
      socket = await pending.timeout(const Duration(seconds: 10));
    } on TimeoutException {
      // Az időtúllépés nem állítja le a kapcsolódást: ha később mégis megnyílik, bezárjuk.
      unawaited(pending.then<void>((s) => s.close(), onError: (Object _) {}));
      rethrow;
    }
    socket.pingInterval = const Duration(seconds: 20);
    return WebSocketConnectChannel._(socket);
  }

  @override
  late final Stream<ConnectMessage> messages = _socket
      .where((data) => data is String)
      .map((data) {
        try {
          return ConnectMessage.fromJson(jsonDecode(data as String) as Json);
        } on Object {
          return null;
        }
      })
      .where((m) => m != null)
      .cast<ConnectMessage>()
      .asBroadcastStream();

  @override
  bool send(Json message) {
    if (_socket.readyState != WebSocket.open) return false;
    _socket.add(jsonEncode(message));
    return true;
  }

  @override
  Future<void> close() => _socket.close();
}
