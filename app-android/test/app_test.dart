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
import 'package:vela_mobile/src/library/artist_page.dart';
import 'package:vela_mobile/src/now/lyrics_page.dart';
import 'package:vela_mobile/src/now/now_playing.dart';
import 'package:vela_mobile/src/platform.dart';
import 'package:vela_mobile/src/settings/automix_page.dart';
import 'package:vela_mobile/src/shell/shell.dart';
import 'package:vela_mobile/src/start/login_page.dart';
import 'package:vela_mobile/src/videos/videos_page.dart';
import 'package:vela_ui/vela_ui.dart';

final tracks = [trackJson(11, title: 'Partvonal'), trackJson(12, title: 'Sólyom', no: 2)];

Map<String, Object?> listJson(int id, String name, {int count = 2}) =>
    {'id': id, 'name': name, 'trackCount': count, 'durationMs': count * 298000, 'covers': ['c1']};

/// A felfedezés adatai (alapból még semmi nincs elemezve; a teszt átírhatja).
Map<String, Object?> discoverJson = {'analyzed': 0, 'tracks': 2, 'mixes': [], 'rare': []};

Map<String, Object?> suggestionJson(Map<String, Object?> track, List<String> reasons) => {'track': track, 'reasons': reasons, 'bpm': 92.0, 'camelot': '8A'};

Map<String, Object?> videoJson(int id, String title, {String artist = 'Lidia Mare', String kind = 'klip', int chapters = 0}) => {
      'id': id,
      'title': title,
      'artist': artist,
      'artistId': artist == 'Lidia Mare' ? 7 : null,
      'year': 2016,
      'kind': kind,
      'durationMs': kind == 'koncert' ? 600000 : 252000,
      'container': 'matroska,webm',
      'videoCodec': 'h264',
      'width': 1920,
      'height': 1080,
      'audioCodec': 'flac',
      'audioRate': 48000,
      'audioBits': 24,
      'audioChannels': 6,
      'audioReady': true,
      'fileSize': 1000,
      'chapterCount': chapters,
    };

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
      '/api/albums': (r) => r.url.queryParameters['release'] == 'ep'
          ? {
              'items': [
                {...albumJson(3, title: 'Só és szél'), 'releaseType': 'single'},
              ],
              'total': 1,
            }
          : {'items': [albumJson(1), albumJson(2, title: 'Csendes órák', artist: 'Kovács Trió')], 'total': 2},
      '/api/favorites': (_) => {'tracks': [], 'albums': []},
      '/api/videos': (_) => [videoJson(3, 'Élő a Partvonalon', kind: 'koncert', chapters: 2), videoJson(4, 'Porvihar', artist: 'The Drift Line')],
      '/api/videos/3': (_) => {
            ...videoJson(3, 'Élő a Partvonalon', kind: 'koncert', chapters: 2),
            'path': '/videok/elo.mkv',
            'audioState': 'kesz',
            'chapters': [
              {'startMs': 0, 'endMs': 300000, 'title': 'Partvonal', 'trackId': 11, 'trackQuality': 'hires', 'trackFormat': 'FLAC 24/96'},
              {'startMs': 300000, 'endMs': 600000, 'title': 'Világítótorony'},
            ],
          },
      '/api/artists/7': (_) => {
            'artist': {'id': 7, 'name': 'Lidia Mare', 'albumCount': 2, 'trackCount': 2},
            'albums': [albumJson(1), {...albumJson(3, title: 'Só és szél'), 'releaseType': 'single'}],
            'appearsOn': [],
          },
      '/api/artists/7/top': (_) => [tracks[1]],
      '/api/artists/7/similar': (_) => [
            {'id': 8, 'name': 'Kovács Trió', 'albumCount': 1, 'trackCount': 1},
          ],
      '/api/tracks': (_) => {
            'items': [
              {...tracks[0], 'bpm': 92.4, 'camelot': '8A', 'keyTonic': 'A', 'keyScale': 'minor', 'loudness': -9.1},
              {...tracks[1], 'bpm': 128.0, 'camelot': '9B', 'keyTonic': 'G', 'keyScale': 'major', 'loudness': -7.3},
            ],
            'total': 2,
          },
      'PUT /api/favorites/tracks/11': (_) => null,
      '/api/playlists': (_) => [listJson(5, 'Esti válogatás')],
      '/api/server': (_) => {'name': 'vela-01', 'version': '0.1.0', 'library': {'artists': 2, 'albums': 2, 'tracks': 4, 'totalBytes': 1}, 'transcoding': ['flac']},
      'POST /api/plays': (_) => null,
      '/api/connect/devices': (_) => {'enabled': connectOn, 'devices': [], 'active': null},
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

/// A Connect: be van-e kapcsolva a szerveren (alapból nem), és a hamis kapcsolat.
var connectOn = false;
late FakeConnectChannel channel;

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
  channel = FakeConnectChannel();
  final client = server.connect(serverUrl, token: 'tok-1');
  container = ProviderContainer(overrides: [
    preferencesProvider.overrideWithValue(p),
    connectChannelProvider.overrideWithValue((_) async => channel),
    connectPlatformProvider.overrideWithValue(api.DevicePlatform.android),
    outputSettingsProvider.overrideWith(MemorySettings.new),
    devicesProvider.overrideWith((ref) async => const [
          AudioDevice(id: 'android:speaker', name: 'A telefon hangszórója', isDefault: false, asio: false, note: 'A rendszer keverőjén át.'),
          AudioDevice(id: 'android:usb', name: 'Partvonal DAC', isDefault: false, asio: false, note: 'Bit-perfect: 44,1–384 kHz, 16/24/32 bit'),
          AudioDevice(id: 'android:bluetooth', name: 'Só és szél fülhallgató', isDefault: false, asio: false, note: 'A rendszer újrakódolja: bit-perfect nem lehet.'),
        ]),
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
    expect(find.text('Neked összeállított mixek'), findsOneWidget);
    expect(find.text('Lidia Mare és Kovács Trió'), findsOneWidget);
    // A hangulat szerinti mix a Felfedezés fülön van.
    expect(find.text('Hangulat szerint'), findsNothing);
    await tester.tap(find.text('Felfedezés'));
    await tester.pumpAndSettle();
    expect(find.text('Hangulat szerint'), findsOneWidget);
    expect(find.text('Pörgős'), findsOneWidget);
    await tester.tap(find.text('Kezdőlap'));
    await tester.pumpAndSettle();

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

  testWidgets('kimenet: a jelút lapján választható (USB DAC, Bluetooth), a beállításokban is látszik', (tester) async {
    await pumpShell(tester);
    await tester.tap(find.byTooltip('Kimenet és jelút'));
    await tester.pumpAndSettle();
    expect(find.text('Automatikus'), findsOneWidget);
    expect(find.text('Most: Partvonal DAC, bit-perfect, ha lehet.'), findsOneWidget);
    expect(find.text('Bit-perfect: 44,1–384 kHz, 16/24/32 bit'), findsOneWidget);
    await tester.tap(find.text('Só és szél fülhallgató'));
    await tester.pumpAndSettle();
    expect(container.read(outputSettingsProvider).deviceId, 'android:bluetooth');
    expect(engines.last.deviceId, 'android:bluetooth', reason: 'a lejátszó az új kimenettel nyílik újra');
    await tester.tap(find.text('Partvonal DAC'));
    await tester.pumpAndSettle();
    expect(engines.last.deviceId, 'android:usb');
    Navigator.of(tester.element(find.text('Automatikus'))).pop();
    await tester.pumpAndSettle();

    await tester.tap(find.byWidgetPredicate((w) => w is Semantics && w.properties.label == 'Beállítások'));
    await tester.pumpAndSettle();
    expect(find.text('USB DAC'), findsOneWidget);
    await tester.tap(find.text('Kimenet'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Automatikus'));
    await tester.pumpAndSettle();
    expect(container.read(outputSettingsProvider).deviceId, isNull);
    expect(tester.takeException(), isNull);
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

  testWidgets('Gyűjteményem: a részek listája, albumrács és listák', (tester) async {
    await pumpShell(tester);
    await tester.tap(find.text('Gyűjteményem'));
    await tester.pumpAndSettle();
    for (final t in ['Lejátszási listák', 'Albumok', 'Számok', 'Videók', 'Előadók', 'Mixek és rádió', 'Mappák']) {
      expect(find.text(t), findsOneWidget);
    }
    await tester.tap(find.text('Albumok'));
    await tester.pumpAndSettle();
    expect(find.text('Albumok'), findsNWidgets(2), reason: 'a cím és a kiadástípus szűrője');
    expect(find.text('2 album'), findsOneWidget);

    // A kiadás típusa szerinti szűrő: EP-k és kislemezek.
    await tester.ensureVisible(find.text('EP-k és kislemezek'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('EP-k és kislemezek'));
    await tester.pumpAndSettle();
    expect(find.text('1 kiadás'), findsOneWidget);
    expect(find.text('Só és szél'), findsOneWidget);
    await tester.ensureVisible(find.text('Minden kiadás'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Minden kiadás'));
    await tester.pumpAndSettle();
    expect(find.text('2 album'), findsOneWidget);

    await tester.tap(find.byTooltip('Vissza'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Lejátszási listák'));
    await tester.pumpAndSettle();
    expect(find.text('Új lista'), findsOneWidget);
    expect(find.text('Kedvenc dalok'), findsOneWidget);
    expect(find.text('Esti válogatás'), findsOneWidget);
    expect(find.text('Neked készült'), findsOneWidget);
    expect(find.text('Saját listák'), findsOneWidget);
  });

  testWidgets('előadó: Top 5, videóklippek; az összes szám lenyitva, rendezhetően; sávok, hasonló előadók', (tester) async {
    await pumpShell(tester);
    await tester.pumpWidget(app(const ArtistPage(id: 7, name: 'Lidia Mare')));
    await tester.pumpAndSettle();
    expect(find.text('Lidia Mare'), findsWidgets);
    expect(find.text('Rádió'), findsOneWidget);
    expect(find.text('Top 5'), findsOneWidget);
    expect(find.text('legnépszerűbb számai'), findsOneWidget);
    expect(find.text('Videóklippek'), findsOneWidget);
    expect(find.text('Élő a Partvonalon'), findsOneWidget);

    await tester.scrollUntilVisible(find.text('Összes szám (2)'), 200, scrollable: _vertical);
    await tester.ensureVisible(find.text('Összes szám (2)'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Összes szám (2)'));
    await tester.pumpAndSettle();
    await tester.scrollUntilVisible(find.text('Rendezés'), 200, scrollable: _vertical);
    await tester.pumpAndSettle();
    expect(find.textContaining('92 BPM · 8A · −9,1 dB'), findsOneWidget);

    // Rendezés tempó szerint: először növekvő, újra választva csökkenő.
    double y(String t) => tester.getTopLeft(find.textContaining(t)).dy;
    await tester.tap(find.text('Rendezés'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Tempó (BPM)'));
    await tester.pumpAndSettle();
    double yAll(String t) => tester.getTopLeft(find.textContaining(t).last).dy;
    expect(y('92 BPM'), lessThan(yAll('128 BPM')));
    await tester.tap(find.text('Tempó (BPM) ↑'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Tempó (BPM)'));
    await tester.pumpAndSettle();
    expect(yAll('128 BPM'), lessThan(y('92 BPM')));
    expect(find.text('Tempó (BPM) ↓'), findsOneWidget);

    await tester.scrollUntilVisible(find.text('Hasonló előadók'), -200, scrollable: _vertical);
    await tester.pumpAndSettle();
    expect(find.text('Kovács Trió'), findsOneWidget);
    await tester.scrollUntilVisible(find.text('EP-k és kislemezek'), 200, scrollable: _vertical);
    expect(find.text('EP-k és kislemezek'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('videók: kiemelt koncert, a lejátszó a motorral szól, a számokra ugrik; a mini lejátszó a videót nyitja', (tester) async {
    await pumpShell(tester);
    // A Videók a Gyűjteményem listájáról nyílik.
    await tester.tap(find.text('Gyűjteményem'));
    await tester.pumpAndSettle();
    await tester.ensureVisible(find.text('Videók'));
    await tester.tap(find.text('Videók'));
    await tester.pumpAndSettle();
    expect(find.text('KONCERT · 2 SZÁM · 1080p'), findsOneWidget);
    expect(find.text('Klipek'), findsOneWidget);

    await tester.tap(find.text('Lejátszás'));
    await tester.pumpAndSettle();
    expect(find.byType(VideoPlayerPage), findsOneWidget);
    expect(engines.single.loaded, ['http://vela.local:8080/api/videos/3/audio']);
    expect(find.text('MOST SZÓL · 1/2'), findsOneWidget);
    expect(find.text('24/96'), findsOneWidget, reason: 'a zenetárbeli szám minősége');
    expect(find.text('FLAC 5.1 · 24/48'), findsOneWidget);

    await tester.tap(find.text('Világítótorony'));
    await tester.pump();
    expect(engines.single.calls.last, 'seek 300');
    engines.single.emit(const PositionChanged(index: 0, secs: 301));
    await tester.pump();
    expect(find.text('MOST SZÓL · 2/2'), findsOneWidget);

    // Bezárva a hang szól tovább; a mini lejátszóra koppintva a videó nyílik újra.
    await tester.tap(find.byTooltip('Bezárás'));
    await tester.pumpAndSettle();
    expect(find.byType(VideoPlayerPage), findsNothing);
    await tester.tap(find.text('Élő a Partvonalon').last);
    await tester.pumpAndSettle();
    expect(find.byType(VideoPlayerPage), findsOneWidget);
    expect(tester.takeException(), isNull);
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

  testWidgets('Most szól: ujjal húzva nyílik és zárul, a borító lapozható, a szív dobban', (tester) async {
    await pumpShell(tester);
    container.read(playerProvider.notifier).playTracks([for (final t in tracks) api.Track.fromJson(t)]);
    const output = OutputFormat(rate: 48000, channels: 2, containerBits: 32, validBits: 24, dop: false, nativeDsd: false, shared: false);
    engines.single.emit(const TrackStarted(index: 0, path: 'x', source: flac2496, output: output, verdict: PathVerdict(bitPerfect: true, chipText: 'Bit-perfect', reasons: [])));
    await tester.pump(const Duration(milliseconds: 300));

    // Lassan felfelé húzva a lejátszósávot: a Most szól az ujjat követi, elengedve kinyílik.
    final up = await tester.startGesture(tester.getCenter(find.byType(MiniPlayer)));
    for (var i = 0; i < 10; i++) {
      await up.moveBy(const Offset(0, -30));
      await tester.pump(const Duration(milliseconds: 50));
    }
    expect(find.byType(NowPlayingPage), findsOneWidget);
    final top = tester.getTopLeft(find.byType(NowPlayingPage)).dy;
    expect(top, inExclusiveRange(100, 700), reason: 'félúton jár, az ujjal együtt');
    await up.up();
    await tester.pumpAndSettle();
    expect(tester.getTopLeft(find.byType(NowPlayingPage)).dy, 0);

    // A szív dobban (nagyobb lesz), aztán visszaáll.
    await tester.tap(find.byType(HeartIcon));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 120));
    final heart = tester.widget<Transform>(find.descendant(of: find.byType(HeartIcon), matching: find.byType(Transform)));
    expect(heart.transform.getMaxScaleOnAxis(), greaterThan(1.05));
    await tester.pumpAndSettle();
    expect(container.read(favoritesProvider).value?.tracks, contains(11));

    // A borítót balra húzva a következő szám jön; szünetben is elindul.
    engines.single.emit(const StateChanged(PlaybackState.paused));
    await tester.pump();
    engines.single.calls.clear();
    await tester.fling(find.byType(PageView), const Offset(-300, 0), 1000);
    await tester.pumpAndSettle();
    expect(engines.single.calls.first, 'next');
    expect(engines.single.calls.skip(1), anyElement(anyOf('play', 'togglePause')));

    // Kicsit lehúzva (a képernyő negyedénél kevésbé) rugósan visszaugrik (Z3).
    final small = await tester.startGesture(tester.getCenter(find.text('LEJÁTSZÁS INNEN')));
    for (var i = 0; i < 3; i++) {
      await small.moveBy(const Offset(0, 30));
      await tester.pump(const Duration(milliseconds: 80));
    }
    expect(tester.getTopLeft(find.byType(NowPlayingPage)).dy, greaterThan(40), reason: 'a lap az ujjal együtt lejjebb van');
    await small.up();
    await tester.pumpAndSettle();
    expect(find.byType(NowPlayingPage), findsOneWidget);
    expect(tester.getTopLeft(find.byType(NowPlayingPage)).dy, 0);

    // Lassan lefelé húzva bezárul.
    final down = await tester.startGesture(tester.getCenter(find.text('LEJÁTSZÁS INNEN')));
    for (var i = 0; i < 12; i++) {
      await down.moveBy(const Offset(0, 40));
      await tester.pump(const Duration(milliseconds: 80));
    }
    await down.up();
    await tester.pumpAndSettle();
    expect(find.byType(NowPlayingPage), findsNothing);
    expect(tester.takeException(), isNull);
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

  testWidgets('Connect: a PC távirányítója, eszközválasztó lap, átvétel a telefonra', (tester) async {
    connectOn = true;
    addTearDown(() => connectOn = false);
    await pumpShell(tester);
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
    await tester.pump();
    Map<String, Object?> dev(int id, String name, String platform) =>
        {'id': id, 'name': name, 'platform': platform, 'online': true, 'output': id == 9 ? 'Topping G5 · USB' : null, 'lastSeenAt': '2026-12-12T10:00:00Z'};
    channel.receive({'type': 'welcome', 'device': 7, 'active': 9, 'devices': [dev(7, 'Anna telefonja', 'android'), dev(9, 'Nappali PC', 'windows')]});
    channel.receive({'type': 'queue', 'device': 9, 'revision': 1, 'items': [for (final t in tracks) {'track': t}]});
    channel.receive({'type': 'state', 'device': 9, 'state': {'revision': 1, 'index': 1, 'positionMs': 2000, 'playing': true, 'format': 'DSF DSD128 · Bit-perfect'}});
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));
    expect(channel.sent.first, {'type': 'hello', 'platform': 'android', 'output': null});

    // Itt nem szól semmi: a mini lejátszó a PC-n szóló számot mutatja.
    expect(find.text('Itt szól: Nappali PC'), findsOneWidget);
    await tester.tap(find.byType(MiniPlayer));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.text('Nappali PC · DSF DSD128 · Bit-perfect'), findsOneWidget);
    await tester.tap(find.byType(VelaPlayButton).last);
    await tester.pump();
    final command = channel.last('command')!;
    expect((command['target'], (command['command'] as Map)['action']), (9, 'pause'));

    // Eszközválasztó: a telefonra veszi át.
    await tester.tap(find.text('Nappali PC'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.text('Lejátszás itt'), findsOneWidget);
    expect(find.text('Vela Windows · Topping G5 · USB · DSF DSD128'), findsOneWidget);
    await tester.tap(find.text('Ez a telefon'));
    await tester.pump();
    expect(channel.last('transfer'), {'type': 'transfer', 'from': 9, 'to': 7});
    channel.receive({'type': 'takeover', 'from': 9, 'tracks': tracks, 'index': 1, 'positionMs': 2500, 'playing': true, 'automix': false});
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));
    expect(engines.last.calls, containsAllInOrder(['load 2 1', 'seek 2']));
    expect(container.read(playerProvider).remote, isNull);
    expect(container.read(toastProvider)?.text, 'Most ezen az eszközön szól.');
    expect(tester.takeException(), isNull);
  });
}

/// Az oldal függőleges görgetője (a vízszintes polcok helyett).
final _vertical = find.byWidgetPredicate((w) => w is Scrollable && w.axisDirection == AxisDirection.down).first;
