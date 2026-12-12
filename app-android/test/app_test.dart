import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:shared_preferences_platform_interface/in_memory_shared_preferences_async.dart';
import 'package:shared_preferences_platform_interface/shared_preferences_async_platform_interface.dart';
import 'package:vela_api/vela_api.dart' as api;
import 'package:vela_core/testing.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_mobile/src/now/lyrics_page.dart';
import 'package:vela_mobile/src/now/now_playing.dart';
import 'package:vela_mobile/src/platform.dart';
import 'package:vela_mobile/src/settings/automix_page.dart';
import 'package:vela_mobile/src/shell/shell.dart';
import 'package:vela_mobile/src/start/login_page.dart';
import 'package:vela_ui/vela_ui.dart';

final tracks = [trackJson(11, title: 'Partvonal'), trackJson(12, title: 'Sólyom', no: 2)];

Map<String, Object?> listJson(int id, String name, {int count = 2}) =>
    {'id': id, 'name': name, 'trackCount': count, 'durationMs': count * 298000, 'covers': ['c1']};

/// A felfedezés adatai (alapból még semmi nincs elemezve; a teszt átírhatja).
Map<String, Object?> discoverJson = {'analyzed': 0, 'tracks': 2, 'mixes': [], 'rare': []};

Map<String, Object?> suggestionJson(Map<String, Object?> track, List<String> reasons) => {'track': track, 'reasons': reasons, 'bpm': 92.0, 'camelot': '8A'};

FakeServer library() => FakeServer({
      '/api/discover': (_) => discoverJson,
      '/api/mixes/calm': (_) => {'mood': 'calm', 'name': 'Nyugalom', 'tracks': [for (final t in tracks) suggestionJson(t, ['mood:calm'])]},
      'POST /api/radio': (_) => {'tracks': [suggestionJson(tracks[0], ['seed']), suggestionJson(tracks[1], ['tempo'])]},
      'POST /api/recommendations/continue': (_) => {'tracks': []},
      'POST /api/automix/plan': (_) => {
            'tempoMatch': true,
            'keyMatch': true,
            'skipAlbums': true,
            'length': 8,
            'transitions': [
              {'from': 11, 'to': 12, 'kind': 'mix', 'outAt': 280.0, 'inAt': 0.5, 'length': 8.0, 'fromBpm': 92.0, 'toBpm': 94.0, 'syncBpm': 94.0, 'fromKey': '8A', 'toKey': '8A'},
            ],
          },
      '/api/home': (_) => {
            'continueListening': {'album': albumJson(1), 'track': tracks[1], 'position': 2},
            'recentlyAdded': [albumJson(1), albumJson(2, title: 'Csendes órák', artist: 'Kovács Trió', quality: 'hires', format: 'FLAC 24/96')],
            'recentlyPlayed': [],
          },
      '/api/albums/1': (_) => {
            'album': albumJson(1),
            'versionId': 1,
            'versions': [
              {'id': 1, 'format': 'DSF DSD128', 'quality': 'dsd', 'sampleRate': 5644800, 'dsd': true, 'trackCount': 2, 'durationMs': 596000, 'totalBytes': 600000000, 'codec': 'DSD', 'channels': 2},
            ],
            'tracks': tracks,
          },
      '/api/albums': (_) => {'items': [albumJson(1), albumJson(2, title: 'Csendes órák', artist: 'Kovács Trió')], 'total': 2},
      '/api/favorites': (_) => {'tracks': [], 'albums': []},
      '/api/playlists': (_) => [listJson(5, 'Esti válogatás')],
      '/api/server': (_) => {'name': 'vela-01', 'version': '0.1.0', 'library': {'artists': 2, 'albums': 2, 'tracks': 4, 'totalBytes': 1}, 'transcoding': ['flac']},
      'POST /api/plays': (_) => null,
      '/api/tracks/11/lyrics': (_) => {
            'source': 'lrclib',
            'synced': true,
            'instrumental': false,
            'lines': [
              {'ms': 0, 'text': 'Lassan süllyed a part'},
              {'ms': 8000, 'text': 'a hullámok alatt'},
            ],
          },
    });

late ProviderContainer container;
late List<FakeEngine> engines;

Future<void> setPhone(WidgetTester tester) async {
  tester.view.physicalSize = const Size(1170, 2532);
  tester.view.devicePixelRatio = 3;
  addTearDown(tester.view.reset);
}

Future<SharedPreferencesWithCache> prefs(WidgetTester tester) async {
  SharedPreferencesAsyncPlatform.instance = InMemorySharedPreferencesAsync.empty();
  return (await tester.runAsync(() => SharedPreferencesWithCache.create(cacheOptions: const SharedPreferencesWithCacheOptions())))!;
}

Widget app(Widget home) => UncontrolledProviderScope(
      container: container,
      child: MaterialApp(
        theme: VelaTheme.dark(),
        builder: (context, child) => Stack(children: [child!, Overlay(initialEntries: [OverlayEntry(builder: (_) => const ToastHost())])]),
        home: home,
      ),
    );

Future<void> pumpShell(WidgetTester tester, {String? wifiQuality}) async {
  await setPhone(tester);
  final p = await prefs(tester);
  engines = [];
  final server = library();
  final client = server.connect(serverUrl, token: 'tok-1');
  container = ProviderContainer(overrides: [
    preferencesProvider.overrideWithValue(p),
    outputSettingsProvider.overrideWith(MemorySettings.new),
    sessionProvider.overrideWith(() => FixedSession(LoggedIn(client: client, user: user, serverName: 'vela-01', sessionId: 7))),
    connectionProvider.overrideWith(QuietMonitor.new),
    coverCacheDirProvider.overrideWith((ref) async => null),
    coverImageProvider.overrideWith((ref, arg) => null),
    serverCoverColorProvider.overrideWith((ref, id) async => const Color(0xFF345678)),
    networkKindProvider.overrideWith((ref) => Stream.value(NetworkKind.mobile)),
    streamFormatProvider.overrideWith((ref) => (_) => androidStreamFormat(ref)),
    engineFactoryProvider.overrideWithValue(({deviceId, required hold, nativeDsd = true}) {
      final e = FakeEngine(deviceId: deviceId, hold: hold, nativeDsd: nativeDsd);
      engines.add(e);
      return e;
    }),
  ]);
  addTearDown(container.dispose);
  container.listen(networkKindProvider, (_, _) {});
  await tester.runAsync(() => container.read(sessionProvider.future));
  await tester.pumpWidget(app(const Shell()));
  await tester.pump();
  await tester.pump(const Duration(milliseconds: 400));
}

class _Recorder extends SessionController {
  _Recorder(this.server);
  final FakeServer server;

  @override
  Future<SessionState> build() async => const LoggedOut();

  @override
  Future<void> login({required Uri server, required String serverName, required String username, required String password, required bool remember}) async {
    final client = this.server.connect(server);
    final r = await client.login(username, password, deviceName: 'Pixel');
    state = AsyncData(LoggedIn(client: client, user: r.user, serverName: serverName));
  }
}

void main() {
  setUp(() => discoverJson = {'analyzed': 0, 'tracks': 2, 'mixes': [], 'rare': []});

  testWidgets('kezdőlap: napi mixek és hangulat; rádió a műveletek lapjáról, okok a sorban', (tester) async {
    discoverJson = {
      'analyzed': 2,
      'tracks': 2,
      'mixes': [
        {'mood': 'calm', 'name': 'Nyugalom', 'artists': ['Lidia Mare', 'Kovács Trió'], 'trackCount': 2},
      ],
      'rare': [],
    };
    await pumpShell(tester);
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.text('Napi mixek'), findsOneWidget);
    expect(find.text('Lidia Mare és Kovács Trió'), findsOneWidget);
    expect(find.text('Hangulat szerint'), findsOneWidget);
    expect(find.text('Pörgős'), findsOneWidget);

    // Rádió egy albumból a hosszú nyomásra nyíló lapról.
    await tester.drag(find.byType(CustomScrollView).first, const Offset(0, -300));
    await tester.pumpAndSettle();
    await tester.longPress(find.text('Csendes órák'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Rádió indítása'));
    await tester.pumpAndSettle();
    final st = container.read(playerProvider);
    expect(st.from?.name, 'Csendes órák rádió');
    expect(reasonLabels(st.queue[1].suggestion!).first, 'hasonló tempó');

    // Napi mix.
    await tester.drag(find.byType(CustomScrollView).first, const Offset(0, 300));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Nyugalom'));
    await tester.pump(const Duration(milliseconds: 100));
    expect(container.read(playerProvider).from?.name, 'Napi mix: Nyugalom');
  });

  testWidgets('kezdőlap → album → lejátszás mobilneten FLAC-ként → mini lejátszó → Most szól → sor', (tester) async {
    await pumpShell(tester);
    expect(find.text('Nemrég hozzáadva'), findsOneWidget);
    expect(find.text('FOLYTASD'), findsOneWidget);
    expect(find.text('Csendes órák'), findsOneWidget);

    await tester.tap(find.text('Fekete tenger').last);
    await tester.pumpAndSettle();
    expect(find.text('Partvonal'), findsOneWidget);
    expect(find.text('Lejátszás'), findsOneWidget);

    await tester.tap(find.text('Sólyom'));
    await tester.pump();
    // Mobilneten a szerver FLAC 16/48-ra kódolja át (alapértelmezés).
    expect(engines.single.loaded, [
      'http://vela.local:8080/api/tracks/11/stream?format=flac',
      'http://vela.local:8080/api/tracks/12/stream?format=flac',
    ]);
    expect(engines.single.calls, contains('load 2 1'));
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.byType(MiniPlayer), findsOneWidget);

    await tester.tap(find.byType(MiniPlayer));
    await tester.pumpAndSettle();
    expect(find.byType(NowPlayingPage), findsOneWidget);
    expect(find.text('LEJÁTSZÁS INNEN'), findsOneWidget);
    expect(find.textContaining('átkódolva'), findsOneWidget);

    await tester.tap(find.byTooltip('Lejátszási sor'));
    await tester.pumpAndSettle();
    expect(find.text('Lejátszási sor'), findsOneWidget);
    expect(find.text('Sorrendben'), findsOneWidget);
    expect(find.text('KÖVETKEZIK'), findsOneWidget);
  });

  testWidgets('dalszöveg: a Most szólból nyílik; késleltetés a beállításokban', (tester) async {
    await pumpShell(tester);
    container.read(playerProvider.notifier).playTracks([for (final t in tracks) api.Track.fromJson(t)]);
    await tester.pump(const Duration(milliseconds: 300));
    await tester.tap(find.byType(MiniPlayer));
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('Dalszöveg'));
    await tester.pumpAndSettle();
    expect(find.byType(LyricsPage), findsOneWidget);
    expect(find.text('Szinkronizált'), findsOneWidget);
    expect(find.text('a hullámok alatt'), findsOneWidget);

    await tester.tap(find.byTooltip('Dalszöveg beállításai'));
    await tester.pumpAndSettle();
    expect(find.text('Szinkronizált · LRCLIB'), findsOneWidget);
    await tester.tap(find.byTooltip('A szöveg fél másodperccel később'));
    await tester.pumpAndSettle();
    expect(find.text('+0,5 s'), findsNWidgets(2));
    expect(container.read(preferencesProvider).getInt('lyrics.offset.11'), 500);
    expect(tester.takeException(), isNull);
  });

  testWidgets('Zenetár: albumrács és listák', (tester) async {
    await pumpShell(tester);
    await tester.tap(find.text('Zenetár'));
    await tester.pumpAndSettle();
    expect(find.text('Albumok'), findsOneWidget);
    expect(find.text('2 album'), findsOneWidget);

    await tester.ensureVisible(find.text('Listák'));
    await tester.tap(find.text('Listák'));
    await tester.pumpAndSettle();
    expect(find.text('Új lista'), findsOneWidget);
    expect(find.text('Kedvenc dalok'), findsOneWidget);
    expect(find.text('Esti válogatás'), findsOneWidget);
  });

  testWidgets('belépés: a talált szerver, hibás jelszó', (tester) async {
    await setPhone(tester);
    final server = FakeServer({
      'POST /api/auth/login': (_) => jsonResponse({'error': {'code': 'invalid_credentials', 'message': 'Hibás adatok.'}}, 401),
    });
    container = ProviderContainer(overrides: [
      sessionProvider.overrideWith(() => _Recorder(server)),
      clientFactoryProvider.overrideWithValue(server.connect),
      serverDiscoveryProvider.overrideWith((ref) async => const [FoundServer(name: 'vela-01', host: 'vela.local', port: 8080)]),
      deviceNameProvider.overrideWithValue('Pixel'),
    ]);
    addTearDown(container.dispose);
    await tester.pumpWidget(app(const LoginPage(state: LoggedOut())));
    await tester.pump();
    await tester.pump();
    expect(find.text('vela-01'), findsOneWidget);
    expect(find.text('megtalálva'), findsOneWidget);

    Finder field(String label) => find.descendant(of: find.widgetWithText(VelaField, label), matching: find.byType(TextField));
    await tester.enterText(field('Felhasználónév'), 'peti');
    await tester.enterText(field('Jelszó'), 'rossz');
    await tester.tap(find.text('Belépés'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 600));
    expect(find.text('Hibás felhasználónév vagy jelszó.'), findsOneWidget);
  });

  testWidgets('Automix: gomb a Most szólban, kártya és átmenet a sorban, átúsztatás, beállítások', (tester) async {
    await pumpShell(tester);
    container.read(playerProvider.notifier).playTracks([for (final t in tracks) api.Track.fromJson(t)]);
    const output = OutputFormat(rate: 48000, channels: 2, containerBits: 32, validBits: 24, dop: false, nativeDsd: false, shared: false);
    engines.single.emit(const TrackStarted(index: 0, path: 'x', source: flac2496, output: output, verdict: PathVerdict(bitPerfect: true, chipText: 'Bit-perfect', reasons: [])));
    await tester.pump(const Duration(milliseconds: 300));
    await tester.tap(find.byType(MiniPlayer));
    await tester.pumpAndSettle();

    await tester.tap(find.byTooltip('Automix kikapcsolva'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 50));
    expect(container.read(automixSettingsProvider).on, isTrue);
    expect(container.read(preferencesProvider).getBool('player.automix'), isTrue);
    expect(engines.single.transitions.single.toBpm, 94.0);

    await tester.tap(find.byTooltip('Lejátszási sor'));
    await tester.pumpAndSettle();
    expect(find.text('8 mp · tempó- és hangnem-illesztés'), findsOneWidget);
    expect(find.text('8 mp átúsztatás · 92 → 94 BPM · 8A → 8A'), findsOneWidget);
    Navigator.of(tester.element(find.text('Lejátszási sor'))).pop();
    await tester.pumpAndSettle();

    engines.single.emit(const TransitionStarted(from: 0, to: 1, secs: 8));
    engines.single.emit(const TrackStarted(index: 1, path: 'x', source: flac2496, output: output, verdict: PathVerdict(bitPerfect: false, chipText: 'Automix · PCM', reasons: ['Automix · PCM'])));
    engines.single.emit(const PositionChanged(index: 1, secs: 3.5));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 50));
    expect(find.text('Átúsztatás · 3 / 8 mp · 92 → 94 BPM · 8A → 8A'), findsOneWidget);
    await tester.tap(find.text('Átmenet kihagyása'));
    expect(engines.single.calls, contains('seek 3'));

    // Hosszú nyomás: az Automix beállításai.
    await tester.longPress(find.byTooltip('Automix bekapcsolva'));
    await tester.pumpAndSettle();
    expect(find.byType(AutomixPage), findsOneWidget);
    expect(find.text('Tempóillesztés'), findsOneWidget);
    expect(find.textContaining('Automix · PCM', findRichText: true), findsOneWidget);
    expect(tester.takeException(), isNull);
  });
}
