import 'dart:convert';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vela_api/vela_api.dart' as api;
import 'package:vela_core/testing.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart';

const pcm = OutputFormat(rate: 44100, channels: 2, containerBits: 32, validBits: 24, dop: false, nativeDsd: false, shared: false);
const bitPerfect = PathVerdict(bitPerfect: true, chipText: 'Bit-perfect', reasons: []);
const automixPcm = PathVerdict(bitPerfect: false, chipText: 'Automix · PCM', reasons: ['Automix · PCM']);

TrackStarted started(int index, {PathVerdict verdict = bitPerfect}) =>
    TrackStarted(index: index, path: 'x', source: flac2496, output: pcm, verdict: verdict);

void main() {
  late FakeServer server;
  late FakeEngine engine;
  late List<Map<String, Object?>> plans;

  ProviderContainer make({bool on = true}) {
    plans = [];
    server = FakeServer({
      'POST /api/automix/plan': (r) {
        final body = jsonDecode(r.body) as Map<String, Object?>;
        plans.add(body);
        final ids = (body['tracks'] as List).cast<int>();
        return {
          'tempoMatch': true,
          'keyMatch': false,
          'skipAlbums': true,
          'length': body['length'],
          'transitions': [
            for (var i = 0; i + 1 < ids.length; i++)
              switch (ids[i]) {
                // 2 → 3: egy album; 3 → 4: DSD; a többi keverés.
                2 => {'from': 2, 'to': 3, 'kind': 'album', 'fromBpm': 92, 'toBpm': 94},
                3 => {'from': 3, 'to': 4, 'kind': 'format'},
                _ => {
                    'from': ids[i],
                    'to': ids[i + 1],
                    'kind': 'mix',
                    'outAt': 200.5 + ids[i],
                    'inAt': 0.25,
                    'length': 7.9,
                    'fromBpm': 92.0,
                    'toBpm': 94.0,
                    'syncBpm': 94.0,
                    'fromKey': '8A',
                    'toKey': '9A',
                  },
              },
          ],
        };
      },
    });
    final client = server.connect(serverUrl, token: 'tok-1');
    final container = ProviderContainer(overrides: [
      outputSettingsProvider.overrideWith(MemorySettings.new),
      automixSettingsProvider.overrideWith(() => MemoryAutomix(AutomixSettings(on: on, length: 8))),
      sessionProvider.overrideWith(() => FixedSession(LoggedIn(client: client, user: user, serverName: 'vela-otthon', sessionId: 7))),
      connectionProvider.overrideWith(QuietMonitor.new),
      mediaLibraryProvider.overrideWithValue(FakeLibrary(const {})),
      engineFactoryProvider.overrideWithValue(({deviceId, required hold, nativeDsd = true}) => engine = FakeEngine(deviceId: deviceId, hold: hold, nativeDsd: nativeDsd)),
    ]);
    addTearDown(container.dispose);
    return container;
  }

  Future<void> settle() => Future<void>.delayed(const Duration(milliseconds: 10));

  List<api.Track> tracks(int n) => [for (var i = 1; i <= n; i++) api.Track.fromJson(trackJson(i, title: 'Szám $i', no: i))];

  test('Automix: a szerver terve szerint kapja a motor az átmeneteket, a feliratokkal', () async {
    final container = make();
    await container.read(sessionProvider.future);
    final player = container.read(playerProvider.notifier);
    player.playTracks(tracks(5));
    await settle();
    expect(plans.single, {'tracks': [1, 2, 3, 4, 5], 'length': 8.0});
    // Az album- és a formátumhatáron nincs átmenet: csak 1 → 2 és 4 → 5.
    final t = engine.transitions;
    expect([for (final x in t) (x.from, x.to)], [
      (engine.loaded[0], engine.loaded[1]),
      (engine.loaded[3], engine.loaded[4]),
    ]);
    expect((t[0].outAt, t[0].inAt, t[0].length, t[0].fromBpm, t[0].toBpm), (201.5, 0.25, 7.9, 92.0, 94.0));

    final s = container.read(playerProvider);
    expect(s.nextTransition?.to, 2);
    expect(nextTransitionText(s), 'Automix 3:21-kor átúsztat');
    expect(automixSummary(container.read(automixSettingsProvider), s.automix), '8 mp · tempóillesztés');
    final q = s.queue;
    expect(automixStepLabel(s.automix.between(q[0], q[1])!), '8 mp átúsztatás · 92 → 94 BPM · 8A → 9A');
    expect(automixStepLabel(s.automix.between(q[1], q[2])!), isNull, reason: 'albumon belül nincs mit mutatni');
    expect(automixStepLabel(s.automix.between(q[2], q[3])!), 'bit-perfect váltás · eltérő formátum');

    // Átmenet: a jelút „Automix · PCM”, a végén újra bit-perfect.
    engine.emit(started(0));
    await settle();
    engine.emit(const TransitionStarted(from: 0, to: 1, secs: 7.9));
    engine.emit(started(1, verdict: automixPcm));
    engine.emit(const PositionChanged(index: 1, secs: 5.25));
    await settle();
    var p = container.read(playerProvider);
    expect(p.index, 1);
    expect(p.verdict?.chipText, 'Automix · PCM');
    expect(p.automix.active?.from, 0);
    expect(transitionProgressText(p.automix.active!, p.position), '5 / 8 mp · 92 → 94 BPM · 8A → 9A');
    player.skipTransition();
    expect(engine.calls.last, 'seek 5');
    engine.emit(const PathChanged(index: 1, verdict: bitPerfect));
    await settle();
    p = container.read(playerProvider);
    expect(p.verdict?.chipText, 'Bit-perfect');
    expect(p.automix.active, isNull);
    // Számváltáskor a következő szakaszra kér tervet.
    expect(plans.last['tracks'], [2, 3, 4, 5]);
  });

  test('Automix kikapcsolva: nincs tervkérés, a motor üres listát kap; bekapcsoláskor jön a terv', () async {
    final container = make(on: false);
    await container.read(sessionProvider.future);
    final player = container.read(playerProvider.notifier);
    player.playTracks(tracks(3));
    await settle();
    expect(plans, isEmpty);
    expect(engine.calls.where((c) => c.startsWith('transitions')), isEmpty);

    await container.read(automixSettingsProvider.notifier).setOn(true);
    await settle();
    expect(plans.single['tracks'], [1, 2, 3]);
    expect(engine.transitions, hasLength(1), reason: '1 → 2; 2 → 3 egy album');

    await container.read(automixSettingsProvider.notifier).setLength(12);
    await settle();
    expect(plans.last['length'], 12.0);

    await container.read(automixSettingsProvider.notifier).setOn(false);
    await settle();
    expect(engine.calls.last, 'transitions 0');
    expect(container.read(playerProvider).automix.steps, isEmpty);
  });
}
