import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:shared_preferences_platform_interface/in_memory_shared_preferences_async.dart';
import 'package:shared_preferences_platform_interface/shared_preferences_async_platform_interface.dart';
import 'package:vela/src/library/album_page.dart';
import 'package:vela/src/player_controller.dart';
import 'package:vela/src/server/connection.dart';
import 'package:vela/src/server/covers.dart';
import 'package:vela/src/server/session.dart';
import 'package:vela/src/settings.dart';
import 'package:vela/src/shell/shell.dart';
import 'package:vela/src/shell/sidebar.dart';
import 'package:vela/src/ui/widgets.dart';
import 'package:vela_api/vela_api.dart' as api;
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

import 'fakes.dart';

late ProviderContainer container;
late List<FakeEngine> engines;
late FakeServer server;

FakeEngine get engine => engines.last;

final tracks = [trackJson(11, title: 'Partvonal'), trackJson(12, title: 'Só és szél', no: 2)];

FakeServer library() => FakeServer({
      '/api/home': (_) => {
            'continueListening': {'album': albumJson(1), 'track': tracks[1], 'position': 2},
            'recentlyAdded': [albumJson(1), albumJson(2, title: 'Csendes órák', artist: 'Kovács Trió', quality: 'hires', format: 'FLAC 24/96')],
            'recentlyPlayed': [albumJson(1)],
          },
      '/api/albums/1': (_) => {
            'album': albumJson(1),
            'versionId': 1,
            'versions': [
              {'id': 1, 'format': 'DSF DSD128', 'quality': 'dsd', 'sampleRate': 5644800, 'dsd': true, 'trackCount': 2, 'durationMs': 596000, 'totalBytes': 600000000, 'codec': 'DSD', 'channels': 2},
            ],
            'tracks': tracks,
          },
      '/api/favorites': (_) => {'tracks': [], 'albums': []},
      '/api/server': (_) => {'name': 'vela-01', 'version': '0.1.0', 'library': {'artists': 2, 'albums': 2, 'tracks': 4, 'totalBytes': 1}, 'transcoding': ['flac', 'opus256']},
      'POST /api/plays': (_) => null,
    });

Future<void> pumpShell(WidgetTester tester, {Uri? url, Map<String, Object> prefs = const {}, bool asio = true}) async {
  tester.view.physicalSize = const Size(1440, 1000);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  SharedPreferencesAsyncPlatform.instance = InMemorySharedPreferencesAsync.withData({...prefs});
  final p = await tester.runAsync(() => SharedPreferencesWithCache.create(cacheOptions: const SharedPreferencesWithCacheOptions()));
  engines = [];
  server = library();
  final client = server.connect(url ?? serverUrl, token: 'tok-1');
  container = ProviderContainer(overrides: [
    preferencesProvider.overrideWithValue(p!),
    outputSettingsProvider.overrideWith(MemorySettings.new),
    sessionProvider.overrideWith(() => FixedSession(LoggedIn(client: client, user: user, serverName: 'vela-01', sessionId: 7))),
    connectionProvider.overrideWith(QuietMonitor.new),
    coverCacheDirProvider.overrideWith((ref) async => null),
    coverImageProvider.overrideWith((ref, arg) => null),
    serverCoverColorProvider.overrideWith((ref, id) async => const Color(0xFF345678)),
    mediaLibraryProvider.overrideWithValue(FakeLibrary(const {}, asioAvailable: asio)),
    engineFactoryProvider.overrideWithValue(({deviceId, required hold, nativeDsd = true}) {
      final e = FakeEngine(deviceId: deviceId, hold: hold, nativeDsd: nativeDsd);
      engines.add(e);
      return e;
    }),
  ]);
  addTearDown(container.dispose);
  await tester.pumpWidget(UncontrolledProviderScope(
    container: container,
    child: MaterialApp(
      theme: VelaTheme.dark(),
      builder: (context, child) => Stack(children: [child!, Overlay(initialEntries: [OverlayEntry(builder: (_) => const ToastHost())])]),
      home: const Shell(),
    ),
  ));
  await tester.pump();
  await tester.pump(const Duration(milliseconds: 400));
}

Future<void> openSettings(WidgetTester tester) async {
  await tester.tap(find.descendant(of: find.byType(Sidebar), matching: find.text('Beállítások')));
  await tester.pump();
  await tester.pump(const Duration(milliseconds: 400));
}

Future<void> tapAndSettle(WidgetTester tester, Finder f) async {
  await tester.tap(f);
  await tester.pump();
  await tester.pump(const Duration(milliseconds: 400));
}

void main() {
  testWidgets('kezdőlap: folytatás, nemrég hozzáadva, nemrég játszott', (tester) async {
    await pumpShell(tester);
    expect(find.text('FOLYTASD · 2. SZÁM'), findsOneWidget);
    expect(find.text('Nemrég hozzáadva'), findsOneWidget);
    expect(find.text('Csendes órák'), findsOneWidget);
    await tester.dragUntilVisible(find.text('Nemrég játszott'), find.byType(ListView).first, const Offset(0, -300));
    expect(find.text('Nemrég játszott'), findsOneWidget);
    expect(find.text('Kezdőlap'), findsOneWidget);
    expect(server.requests.first.headers['authorization'], 'Bearer tok-1');
    expect(tester.takeException(), isNull);
  });

  testWidgets('album megnyitása: számok, majd lejátszás a szerverről tokennel', (tester) async {
    await pumpShell(tester);
    await tester.tap(find.text('Album megnyitása'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.byType(AlbumPage), findsOneWidget);
    expect(find.text('Partvonal'), findsOneWidget);
    expect(find.text('Só és szél'), findsOneWidget);

    await tester.tap(find.descendant(of: find.byType(AlbumPage), matching: find.byType(VelaPlayButton)));
    await tester.pump();
    expect(engine.serverToken, 'tok-1');
    expect(engine.loaded, [
      'http://vela.local:8080/api/tracks/11/stream',
      'http://vela.local:8080/api/tracks/12/stream',
    ]);
    expect(container.read(playerProvider).from?.name, 'Fekete tenger');
    expect(tester.takeException(), isNull);
  });

  testWidgets('meghallgatás: 30 mp után jelenti a szervernek, egyszer', (tester) async {
    await pumpShell(tester);
    final list = [for (final t in tracks) api.Track.fromJson(t)];
    container.read(playerProvider.notifier).playTracks(list);
    engine.emit(const StateChanged(PlaybackState.playing));
    engine.emit(const PositionChanged(index: 0, secs: 12));
    await tester.pump();
    expect(server.requests.where((r) => r.url.path == '/api/plays'), isEmpty);
    engine.emit(const PositionChanged(index: 0, secs: 31));
    engine.emit(const PositionChanged(index: 0, secs: 32));
    await tester.pump();
    final plays = server.requests.where((r) => r.url.path == '/api/plays').toList();
    expect(plays, hasLength(1));
    expect(plays.single.body, contains('"trackId":11'));
  });

  testWidgets('távoli elérés: a beállított minőségben kéri a számot', (tester) async {
    await pumpShell(tester, url: Uri.parse('https://zene.example.com'), prefs: {'stream.quality': 'opus256'});
    container.read(playerProvider.notifier).playTracks([api.Track.fromJson(tracks[0])]);
    await tester.pump();
    expect(engine.loaded, ['https://zene.example.com/api/tracks/11/stream?format=opus256']);
  });

  testWidgets('otthon mindig az eredeti fájl szól', (tester) async {
    await pumpShell(tester, prefs: {'stream.quality': 'opus256'});
    container.read(playerProvider.notifier).playTracks([api.Track.fromJson(tracks[0])]);
    await tester.pump();
    expect(engine.loaded, ['http://vela.local:8080/api/tracks/11/stream']);
  });

  testWidgets('kijelentkezéskor a szerveres sor leáll', (tester) async {
    await pumpShell(tester);
    container.read(playerProvider.notifier).playTracks([api.Track.fromJson(tracks[0])]);
    await tester.pump();
    final s = container.read(sessionProvider.notifier) as FixedSession;
    s.state = const AsyncData(LoggedOut());
    await tester.pump();
    expect(engine.calls.last, 'stop');
    expect(engine.serverToken, isNull);
    expect(container.read(playerProvider).queue, isEmpty);
  });

  testWidgets('beállítások: ASIO módra váltás, a DSD natívan vagy DoP-pal', (tester) async {
    await pumpShell(tester);
    await openSettings(tester);
    expect(find.text('WASAPI kizárólagos'), findsOneWidget);
    expect(find.text('Natív'), findsNothing, reason: 'WASAPI-n a DSD mindig DoP');

    await tapAndSettle(tester, find.text('ASIO'));
    expect(container.read(outputSettingsProvider).deviceId, 'asio:FiiO ASIO Driver');
    expect(engine.deviceId, 'asio:FiiO ASIO Driver');
    expect(engine.nativeDsd, isTrue);
    expect(find.text('ASIO-meghajtó'), findsOneWidget);
    expect(find.text('FiiO ASIO Driver'), findsOneWidget);
    expect(find.text('A Windows alapértelmezettje'), findsNothing, reason: 'ASIO-módban csak meghajtók');

    await tapAndSettle(tester, find.text('DoP'));
    expect(engine.nativeDsd, isFalse);

    await tapAndSettle(tester, find.text('WASAPI kizárólagos'));
    expect(container.read(outputSettingsProvider).deviceId, isNull);
    expect(find.text('A Windows alapértelmezettje'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('beállítások: ASIO nélküli buildben nincs ASIO mód', (tester) async {
    await pumpShell(tester, asio: false);
    await openSettings(tester);
    expect(find.text('WASAPI kizárólagos'), findsOneWidget);
    expect(find.text('ASIO'), findsNothing);
    expect(tester.takeException(), isNull);
  });
}
