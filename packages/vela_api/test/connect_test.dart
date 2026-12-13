import 'package:test/test.dart';
import 'package:vela_api/vela_api.dart';

Map<String, Object?> _track(int id, String title) => {'id': id, 'title': title, 'albumTitle': 'Hullámtörés', 'durationMs': 200000};

void main() {
  test('a Connect üzenetei', () {
    final welcome = ConnectMessage.fromJson({
      'type': 'welcome',
      'device': 3,
      'active': 4,
      'devices': [
        {
          'id': 4,
          'name': 'Nappali PC',
          'platform': 'windows',
          'output': 'Topping G5 · USB',
          'online': true,
          'lastSeenAt': '2026-12-12T10:00:00Z',
          'state': {'revision': 2, 'index': 1, 'positionMs': 61000, 'playing': true, 'automix': true, 'automixLength': 6},
          'track': _track(7, 'Mólón'),
        },
        {'id': 5, 'name': 'Dolgozószoba PC', 'online': false, 'lastSeenAt': '2026-12-10T10:00:00Z'},
      ],
    });
    expect(welcome, isA<ConnectWelcome>());
    final w = welcome as ConnectWelcome;
    expect((w.device, w.active, w.devices.length), (3, 4, 2));
    final pc = w.devices.first;
    expect((pc.platform, pc.online, pc.track?.title), (DevicePlatform.windows, true, 'Mólón'));
    expect((pc.state?.position, pc.state?.automixLength, pc.state?.shuffle), (const Duration(seconds: 61), 6.0, false));
    expect(w.devices.last.platform, isNull);

    final cmd = ConnectMessage.fromJson({
      'type': 'command',
      'from': 4,
      'command': {'action': 'playNext', 'tracks': [7]},
      'tracks': [_track(7, 'Mólón')],
    }) as RemoteCommandReceived;
    expect((cmd.from, cmd.command.action, cmd.tracks.single.title), (4, 'playNext', 'Mólón'));
    expect(cmd.command.tracks, [7]);

    final takeover = ConnectMessage.fromJson({
      'type': 'takeover',
      'from': 4,
      'tracks': [_track(7, 'Mólón'), _track(8, 'Szélcsend')],
      'index': 1,
      'positionMs': 1500,
      'playing': true,
      'shuffle': false,
      'automix': true,
      'automixLength': 6.0,
    }) as TakeoverReceived;
    expect((takeover.index, takeover.position, takeover.automix, takeover.tracks.length), (1, const Duration(milliseconds: 1500), true, 2));

    final queue = ConnectMessage.fromJson({
      'type': 'queue',
      'device': 4,
      'revision': 2,
      'items': [
        {'track': _track(7, 'Mólón')},
        {'name': 'demo.wav'},
      ],
    }) as RemoteQueueChanged;
    expect((queue.items.first.track?.id, queue.items.last.name), (7, 'demo.wav'));
    expect(ConnectMessage.fromJson({'type': 'újdonság'}), isNull);
  });

  test('a parancsok JSON-ja', () {
    expect(const ConnectCommand.pause().toJson(), {'action': 'pause'});
    expect(const ConnectCommand.seek(Duration(seconds: 5)).toJson(), {'action': 'seek', 'positionMs': 5000});
    expect(const ConnectCommand.load([1, 2], start: 1).toJson(), {'action': 'load', 'tracks': [1, 2], 'start': 1});
    expect(const ConnectCommand.move(0, 2).toJson(), {'action': 'move', 'from': 0, 'to': 2});
    expect(const ConnectCommand.automix(true, length: 6).toJson(), {'action': 'automix', 'on': true, 'length': 6.0});
    final state = const RemotePlayerState(revision: 1, index: 0, position: Duration(seconds: 2), playing: true, format: 'FLAC 24/96');
    expect(RemotePlayerState.fromJson(state.toJson()), state);
  });
}
