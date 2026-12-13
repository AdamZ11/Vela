import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vela_api/vela_api.dart' as api;
import 'package:vela_core/testing.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart';

Map<String, Object?> device(int id, String name, {bool online = true, String platform = 'windows'}) =>
    {'id': id, 'name': name, 'platform': platform, 'online': online, 'lastSeenAt': '2026-12-12T10:00:00Z'};

void main() {
  late FakeEngine engine;
  late FakeConnectChannel channel;
  var enabled = true;

  ProviderContainer make({Completer<api.ConnectChannel>? gate}) {
    channel = FakeConnectChannel();
    final server = FakeServer({
      'GET /api/connect/devices': (_) => {'enabled': enabled, 'devices': [], 'active': null},
    });
    final client = server.connect(serverUrl, token: 'tok-1');
    final container = ProviderContainer(overrides: [
      outputSettingsProvider.overrideWith(MemorySettings.new),
      automixSettingsProvider.overrideWith(() => MemoryAutomix(const AutomixSettings(on: true, length: 6))),
      sessionProvider.overrideWith(() => FixedSession(LoggedIn(client: client, user: user, serverName: 'vela-otthon', sessionId: 7))),
      connectionProvider.overrideWith(QuietMonitor.new),
      mediaLibraryProvider.overrideWithValue(FakeLibrary(const {})),
      engineFactoryProvider.overrideWithValue(({deviceId, required hold, nativeDsd = true}) => engine = FakeEngine(deviceId: deviceId, hold: hold, nativeDsd: nativeDsd)),
      connectPlatformProvider.overrideWithValue(api.DevicePlatform.android),
      connectChannelProvider.overrideWithValue((_) => gate?.future ?? Future.value(channel)),
    ]);
    addTearDown(container.dispose);
    return container;
  }

  Future<void> settle() => Future<void>.delayed(const Duration(milliseconds: 20));

  List<api.Track> tracks(int n) => [for (var i = 1; i <= n; i++) api.Track.fromJson(trackJson(i, title: 'Szám $i', no: i))];

  Future<ProviderContainer> online({List<Map<String, Object?>>? devices, int? active}) async {
    final container = make();
    container.listen(connectProvider, (_, _) {});
    await container.read(sessionProvider.future);
    await settle();
    channel.receive({
      'type': 'welcome',
      'device': 7,
      'active': active,
      'devices': devices ?? [device(7, 'Anna telefonja', platform: 'android'), device(9, 'Nappali PC')],
    });
    await settle();
    return container;
  }

  test('bemutatkozik, és jelenti a saját sorát és állapotát', () async {
    final container = await online();
    expect(container.read(connectProvider).status, ConnectStatus.online);
    expect(channel.sent.first, {'type': 'hello', 'platform': 'android', 'output': null});

    container.read(playerProvider.notifier).playTracks(tracks(3), start: 1);
    engine.emit(const StateChanged(PlaybackState.playing));
    await settle();
    final queue = channel.last('queue')!;
    expect(queue['items'], [{'id': 1}, {'id': 2}, {'id': 3}]);
    final st = channel.last('state')!;
    expect((st['revision'], st['index'], st['playing'], st['automix'], st['automixLength']), (queue['revision'], 1, true, true, 6.0));

    // A pozíció csak ugrásnál megy újra (a többi eszköz előre számol).
    final count = channel.kinds.where((k) => k == 'state').length;
    engine.emit(const PositionChanged(index: 1, secs: 0.3));
    await settle();
    expect(channel.kinds.where((k) => k == 'state').length, count);
    engine.emit(const Seeked(index: 1, secs: 120));
    await settle();
    expect(channel.last('state')!['positionMs'], 120000);
  });

  test('távirányító: a másik eszközön szóló sort mutatja, a parancsok oda mennek', () async {
    final container = await online(active: 9);
    channel.receive({
      'type': 'queue',
      'device': 9,
      'revision': 4,
      'items': [
        {'track': trackJson(1, title: 'Mólón')},
        {'name': 'demo.wav'},
        {'track': trackJson(2, title: 'Szélcsend', no: 2)},
      ],
    });
    channel.receive({
      'type': 'state',
      'device': 9,
      'state': {'revision': 4, 'index': 2, 'positionMs': 61000, 'playing': true, 'format': 'DSF DSD128 · Bit-perfect'},
    });
    await settle();

    // Itt nem szólt semmi: ez az app a Nappali PC távirányítója lett.
    final c = container.read(connectProvider);
    expect(c.target, 9);
    expect(c.device(9)?.track?.title, 'Szélcsend');
    final p = container.read(playerProvider);
    expect(p.remote?.name, 'Nappali PC');
    expect(p.remote?.format, 'DSF DSD128 · Bit-perfect');
    expect((p.index, p.state, p.current?.track?.title, p.queue[1].location), (2, PlaybackState.playing, 'Szélcsend', 'demo.wav'));
    expect(p.position, greaterThanOrEqualTo(const Duration(seconds: 61)));
    expect(p.duration, p.current?.track?.duration, reason: 'a hossz a zenetárból, helyi forrás nélkül');
    expect(p.duration, isNotNull);

    final player = container.read(playerProvider.notifier);
    player.togglePlay();
    player.seek(const Duration(seconds: 30));
    player.playNext(tracks(1));
    player.playTracks(tracks(2), start: 1);
    final commands = [for (final m in channel.sent) if (m['type'] == 'command') (m['target'], (m['command'] as Map)['action'])];
    expect(commands, [(9, 'pause'), (9, 'seek'), (9, 'playNext'), (9, 'load')]);
    expect(engine.calls.where((c) => c.startsWith('load') || c == 'togglePause'), isEmpty, reason: 'a helyi motor nem szól');
    expect(container.read(playerProvider).position, const Duration(seconds: 30));

    // A távirányítás alatt a saját (üres) sor nem megy a szerverre.
    expect(channel.kinds.where((k) => k == 'queue').length, 1);

    // A PC eltűnik: vissza a helyi lejátszóhoz.
    channel.receive({'type': 'devices', 'active': null, 'devices': [device(7, 'Anna telefonja', platform: 'android'), device(9, 'Nappali PC', online: false)]});
    await settle();
    expect(container.read(connectProvider).target, isNull);
    expect(container.read(playerProvider).remote, isNull);
    expect(container.read(playerProvider).hasQueue, isFalse);
  });

  test('átadás: innen a PC-re, majd vissza', () async {
    final container = await online();
    final player = container.read(playerProvider.notifier);
    player.playTracks(tracks(3), start: 1);
    engine.emit(const StateChanged(PlaybackState.playing));
    await settle();

    final connect = container.read(connectProvider.notifier);
    connect.select(9);
    expect(channel.last('transfer'), {'type': 'transfer', 'from': 7, 'to': 9});
    expect(container.read(connectProvider).pending, 9);

    // A szerver: a PC átvette, itt meg kell állni.
    channel.receive({'type': 'released', 'to': 9});
    await settle();
    expect(engine.calls.last, 'stop');
    expect(container.read(connectProvider).target, 9);
    expect(container.read(connectProvider).pending, isNull);
    expect(container.read(playerProvider).notice?.text, 'Most itt szól: Nappali PC');

    // Vissza: a PC sora ide jön, ugyanonnan.
    channel.receive({'type': 'queue', 'device': 9, 'revision': 1, 'items': [for (final t in tracks(3)) {'track': trackJson(t.id, title: t.title, no: t.id)}]});
    channel.receive({'type': 'state', 'device': 9, 'state': {'revision': 1, 'index': 1, 'positionMs': 40000, 'playing': true}});
    await settle();
    connect.select(7);
    expect(channel.last('transfer'), {'type': 'transfer', 'from': 9, 'to': 7});
    engine.calls.clear();
    channel.receive({
      'type': 'takeover',
      'from': 9,
      'tracks': [for (final t in tracks(3)) trackJson(t.id, title: t.title, no: t.id)],
      'index': 1,
      'positionMs': 41000,
      'playing': true,
      'shuffle': false,
      'automix': false,
      'automixLength': 10.0,
    });
    await settle();
    expect(engine.calls, containsAllInOrder(['load 3 1', 'seek 41']));
    final p = container.read(playerProvider);
    expect((p.remote, p.index, p.current?.track?.title), (null, 1, 'Szám 2'));
    expect(container.read(connectProvider).target, isNull);
    expect(container.read(automixSettingsProvider).on, isFalse, reason: 'az Automix állapota is átjön');
    expect(container.read(automixSettingsProvider).length, 10);
  });

  test('a másik eszköz parancsai itt hatnak; az offline eszköz nem érhető el', () async {
    final container = await online();
    container.read(playerProvider.notifier).playTracks(tracks(3));
    await settle();
    channel.receive({'type': 'command', 'from': 9, 'command': {'action': 'next'}});
    channel.receive({'type': 'command', 'from': 9, 'command': {'action': 'seek', 'positionMs': 5000}});
    channel.receive({'type': 'command', 'from': 9, 'command': {'action': 'append', 'tracks': [4]}, 'tracks': [trackJson(4, title: 'Hajnal', no: 4)]});
    await settle();
    expect(engine.calls, containsAllInOrder(['next', 'seek 5', 'append 1']));

    channel.receive({'type': 'devices', 'active': 7, 'devices': [device(7, 'Anna telefonja', platform: 'android'), device(9, 'Nappali PC'), device(11, 'Dolgozószoba PC', online: false)]});
    await settle();
    final connect = container.read(connectProvider.notifier);
    connect.select(11);
    final failure = container.read(connectProvider).failure;
    expect((failure?.device, failure?.message), (11, 'Nem érhető el'));
    expect(channel.kinds, isNot(contains('transfer')));
  });

  test('kikapcsolt Connect: nem csatlakozik', () async {
    enabled = false;
    addTearDown(() => enabled = true);
    final container = make();
    container.listen(connectProvider, (_, _) {});
    await container.read(sessionProvider.future);
    await settle();
    expect(container.read(connectProvider).status, ConnectStatus.disabled);
    expect(channel.sent, isEmpty);
  });
  test('kijelentkezés kapcsolódás közben: a később megnyílt csatorna bezárul', () async {
    final gate = Completer<api.ConnectChannel>();
    final container = make(gate: gate);
    container.listen(connectProvider, (_, _) {});
    await container.read(sessionProvider.future);
    await settle();
    (container.read(sessionProvider.notifier) as FixedSession).emit(const LoggedOut());
    await settle();
    gate.complete(channel);
    await settle();
    expect(channel.closed, isTrue, reason: 'a kijelentkezett munkamenet csatornája nem maradhat nyitva');
    expect(container.read(connectProvider).status, ConnectStatus.offline);
  });

  test('véget ért helyi lejátszás után a választás távirányítás, nem átadás', () async {
    final container = await online();
    container.read(playerProvider.notifier).playTracks(tracks(2));
    engine.emit(const StateChanged(PlaybackState.ended));
    await settle();
    expect(container.read(playerProvider).hasQueue, isTrue);
    container.read(connectProvider.notifier).select(9);
    expect(channel.kinds, isNot(contains('transfer')));
    expect(container.read(connectProvider).target, 9);
  });

  test('távirányítás: a tört Automix-hossz megmarad, a ki nem ment parancs jelzést kap', () async {
    final container = await online(active: 9);
    channel.receive({'type': 'queue', 'device': 9, 'revision': 1, 'items': [{'track': trackJson(1, title: 'Mólón')}]});
    channel.receive({
      'type': 'state',
      'device': 9,
      'state': {'revision': 1, 'index': 0, 'positionMs': 0, 'playing': true, 'automix': true, 'automixLength': 6.5},
    });
    await settle();
    expect(container.read(connectProvider).target, 9);
    final player = container.read(playerProvider.notifier);
    player.setAutomix(on: false);
    expect((channel.last('command')!['command'] as Map)['length'], 6.5);

    channel.open = false;
    player.togglePlay();
    expect(container.read(playerProvider).notice?.text, 'Nappali PC nem érhető el.');
  });
}
