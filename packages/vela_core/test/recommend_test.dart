import 'dart:convert';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vela_api/vela_api.dart' as api;
import 'package:vela_core/testing.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart';

Map<String, Object?> suggestion(int id, {List<String> reasons = const ['tempo'], double? bpm = 92, String? camelot = '8A'}) =>
    {'track': trackJson(id, title: 'Szám $id', no: id), 'reasons': reasons, 'bpm': bpm, 'camelot': camelot};

TrackStarted started(int index) => TrackStarted(
      index: index,
      path: 'x',
      source: flac2496,
      output: const OutputFormat(rate: 96000, channels: 2, containerBits: 32, validBits: 24, dop: false, nativeDsd: false, shared: false),
      verdict: const PathVerdict(bitPerfect: true, chipText: 'Bit-perfect', reasons: []),
    );

class AutoContinueOn extends AutoContinueNotifier {
  AutoContinueOn(this.on);
  final bool on;
  @override
  bool build() => on;
}

void main() {
  late FakeServer server;
  late FakeEngine engine;
  late List<Map<String, Object?>> continueBodies;

  ProviderContainer make({bool autoContinue = true}) {
    continueBodies = [];
    server = FakeServer({
      'POST /api/recommendations/continue': (r) {
        final body = jsonDecode(r.body) as Map<String, Object?>;
        continueBodies.add(body);
        final start = 100 + continueBodies.length * 10;
        return {'tracks': [for (var i = 0; i < 3; i++) suggestion(start + i)]};
      },
      'POST /api/radio': (r) {
        final body = jsonDecode(r.body) as Map<String, Object?>;
        if (body['trackId'] == 99) {
          return jsonResponse({'error': {'code': 'not_analyzed', 'message': 'Ez még nincs elemezve.'}}, 409);
        }
        return {
          'tracks': [
            suggestion(body['trackId'] as int, reasons: ['seed']),
            for (var i = 0; i < 4; i++) suggestion(50 + i),
          ],
        };
      },
      'POST /api/recommendations/feedback': (r) => null,
    });
    final client = server.connect(serverUrl, token: 'tok-1');
    final container = ProviderContainer(overrides: [
      outputSettingsProvider.overrideWith(MemorySettings.new),
      autoContinueProvider.overrideWith(() => AutoContinueOn(autoContinue)),
      sessionProvider.overrideWith(() => FixedSession(LoggedIn(client: client, user: user, serverName: 'vela-otthon', sessionId: 7))),
      connectionProvider.overrideWith(QuietMonitor.new),
      mediaLibraryProvider.overrideWithValue(FakeLibrary(const {})),
      engineFactoryProvider.overrideWithValue(({deviceId, required hold, nativeDsd = true}) => engine = FakeEngine(deviceId: deviceId, hold: hold, nativeDsd: nativeDsd)),
    ]);
    addTearDown(container.dispose);
    return container;
  }

  Future<void> settle() => Future<void>.delayed(const Duration(milliseconds: 10));

  List<api.Track> tracks(int n) => [for (var i = 1; i <= n; i++) api.Track.fromJson(trackJson(i, title: 'Album $i', no: i))];

  test('automatikus folytatás: a sor végén hasonló számok jönnek, okokkal', () async {
    final container = make();
    await container.read(sessionProvider.future);
    final player = container.read(playerProvider.notifier);
    player.playTracks(tracks(6));
    await settle();
    expect(continueBodies, isEmpty, reason: 'még messze a sor vége');

    engine.emit(started(3));
    await settle();
    expect(continueBodies, hasLength(1));
    expect(continueBodies.single['recent'], [2, 3, 4, 5, 6]);
    expect(continueBodies.single['exclude'], [1, 2, 3, 4, 5, 6]);
    expect(engine.calls.last, 'append 3');
    final queue = container.read(playerProvider).queue;
    expect(queue, hasLength(9));
    expect(queue.last.suggested, isTrue);
    expect(reasonLabels(queue.last.suggestion!), ['hasonló tempó', '92 BPM · 8A']);
    expect(container.read(playerProvider).notice, isNull, reason: 'csendben kerül a sor végére');

    // Ugyanannál a sornál, amíg van elég, nem kér újra.
    engine.emit(started(4));
    await settle();
    expect(continueBodies, hasLength(1));
  });

  test('kikapcsolva nem folytatja, de a rádió mindig', () async {
    final container = make(autoContinue: false);
    await container.read(sessionProvider.future);
    final player = container.read(playerProvider.notifier);
    player.playTracks(tracks(2));
    await settle();
    expect(continueBodies, isEmpty);

    expect(await player.startRadio(trackId: 7, name: 'Partvonal'), isTrue);
    await settle();
    final st = container.read(playerProvider);
    expect(st.from?.name, 'Partvonal rádió');
    expect(st.from?.isRadio, isTrue);
    expect(st.queue.first.track?.id, 7);
    expect(reasonLabels(st.queue.first.suggestion!).first, 'ebből indult');
    expect(st.queue, hasLength(5));
    engine.emit(started(2));
    await settle();
    expect(continueBodies, hasLength(1), reason: 'a rádió végtelen');
  });

  test('rádió elemzetlen számból: üzenet, a sor marad', () async {
    final container = make();
    await container.read(sessionProvider.future);
    final player = container.read(playerProvider.notifier);
    expect(await player.startRadio(trackId: 99, name: 'Valami'), isFalse);
    expect(container.read(playerProvider).notice?.text, 'Ez még nincs elemezve.');
    expect(container.read(playerProvider).hasQueue, isFalse);
  });

  test('átugrott javaslat: visszajelzés; a rádió kiinduló száma nem számít', () async {
    final container = make();
    await container.read(sessionProvider.future);
    final player = container.read(playerProvider.notifier);
    await player.startRadio(trackId: 7, name: 'Partvonal');
    player.next();
    await settle();
    expect(server.requests.where((r) => r.url.path == '/api/recommendations/feedback'), isEmpty);

    engine.emit(started(1));
    engine.emit(const PositionChanged(index: 1, secs: 5));
    await settle();
    player.next();
    await settle();
    final fb = server.requests.where((r) => r.url.path == '/api/recommendations/feedback').toList();
    expect(fb, hasLength(1));
    expect(jsonDecode(fb.single.body), {'trackId': 50, 'kind': 'skip'});

    // „Ne javasold”: a javaslatai közül kikerül.
    final hidden = container.read(playerProvider).queue[3].track!;
    await player.dontSuggest(hidden);
    expect(container.read(playerProvider).queue.where((q) => q.track?.id == hidden.id), isEmpty);
    expect(container.read(playerProvider).notice?.text, 'Többé nem javasoljuk: ${hidden.title}.');
  });
}
