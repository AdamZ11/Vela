import 'dart:convert';

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:shared_preferences_platform_interface/in_memory_shared_preferences_async.dart';
import 'package:shared_preferences_platform_interface/shared_preferences_async_platform_interface.dart';
import 'package:vela/src/library/album_page.dart';
import 'package:vela/src/library/artists_page.dart';
import 'package:vela/src/library/discover_page.dart';
import 'package:vela/src/library/lists_page.dart';
import 'package:vela/src/library/search_page.dart';
import 'package:vela/src/library/videos_page.dart';
import 'package:vela/src/library/widgets.dart';
import 'package:vela/src/lyrics/lyrics_page.dart';
import 'package:vela/src/now_playing/now_playing_page.dart';
import 'package:vela/src/now_playing/track_panel.dart';
import 'package:vela/src/shell/collection_tabs.dart';
import 'package:vela/src/shell/hover_card.dart';
import 'package:vela/src/shell/nav.dart';
import 'package:vela/src/shell/player_bar.dart';
import 'package:vela/src/shell/shell.dart';
import 'package:vela/src/shell/sidebar.dart';
import 'package:vela_api/vela_api.dart' as api;
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

import 'fakes.dart';

late ProviderContainer container;
late List<FakeEngine> engines;
late FakeServer server;

/// Van-e a szerveren letöltött előadói adat (Wikipédia-leírás, kép); alapból nincs.
var artistInfoOn = false;

/// A Connect: be van-e kapcsolva a szerveren (alapból nem), és a hamis kapcsolat.
var connectOn = false;
late FakeConnectChannel channel;

FakeEngine get engine => engines.last;

final tracks = [trackJson(11, title: 'Partvonal'), trackJson(12, title: 'Só és szél', no: 2)];

/// A szerver listái (a tesztek módosítják).
late List<Map<String, Object?>> lists;

Map<String, Object?> listJson(int id, String name, {int count = 2}) =>
    {'id': id, 'name': name, 'trackCount': count, 'durationMs': count * 298000, 'covers': ['c1']};

Map<String, Object?> artistJson(int id, String name, {int albums = 3}) =>
    {'id': id, 'name': name, 'albumCount': albums, 'trackCount': 2, 'cover': 'c1', 'bestQuality': 'dsd'};

Map<String, Object?> folderJson(String name, String path) =>
    {'name': name, 'path': path, 'trackCount': 2, 'totalBytes': 600000000, 'format': 'DSD128', 'quality': 'dsd'};

Map<String, Object?> suggestionJson(Map<String, Object?> track, List<String> reasons) => {'track': track, 'reasons': reasons, 'bpm': 92.0, 'camelot': '8A'};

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
      '/api/videos': (_) => [videoJson(3, 'Élő a Partvonalon', kind: 'koncert', chapters: 2), videoJson(4, 'Porvihar', artist: 'The Drift Line')],
      '/api/videos/3': (_) => {
            ...videoJson(3, 'Élő a Partvonalon', kind: 'koncert', chapters: 2),
            'path': '/videok/elo.mkv',
            'audioState': 'kesz',
            'chaptersSource': 'musicbrainz',
            'chapters': [
              {'startMs': 0, 'endMs': 300000, 'title': 'Partvonal', 'trackId': 11, 'trackQuality': 'hires', 'trackFormat': 'FLAC 24/96'},
              {'startMs': 300000, 'endMs': 600000, 'title': 'Világítótorony'},
            ],
          },
      '/api/artists': (_) => {'items': [artistJson(32, 'Kovács Trió', albums: 1), artistJson(31, 'Lidia Mare')], 'total': 2},
      '/api/artists/letters': (_) => [
            {'letter': 'K', 'count': 1, 'offset': 0},
            {'letter': 'L', 'count': 1, 'offset': 1},
          ],
      '/api/artists/31': (_) => {
            'artist': artistJson(31, 'Lidia Mare'),
            'albums': [
              albumJson(1),
              {...albumJson(2, title: 'Partvonal'), 'releaseType': 'single'},
              {...albumJson(3, title: 'Élő a Müpában'), 'releaseType': 'live'},
            ],
            'appearsOn': [],
          },
      '/api/artists/31/top': (_) => [tracks.first],
      '/api/artists/31/info': (_) => artistInfoOn
          ? {
              'musicbrainzId': 'aaaaaaaa-1111-4111-8111-111111111111',
              'kind': 'person',
              'country': 'HU',
              'beginYear': 1990,
              'genres': ['Dzsessz'],
              'description': 'Lidia Mare magyar dzsesszénekesnő. Első lemeze 2021-ben jelent meg.',
              'descriptionLang': 'hu',
              'image': 'wiki1',
              'attribution': 'Leírás: Wikipédia (CC BY-SA) · Kép: Wikimedia Commons',
            }
          : jsonResponse({'error': {'code': 'no_artist_info', 'message': 'Ehhez az előadóhoz nincs online adat.'}}, 404),
      '/api/tracks': (_) => {'items': tracks, 'total': tracks.length},
      '/api/browse': (r) => switch (r.url.queryParameters['path']) {
            null => {'breadcrumbs': [], 'folders': [folderJson('zene', '/zene')], 'tracks': []},
            _ => {
                'path': '/zene',
                'root': '/zene',
                'breadcrumbs': [
                  {'name': '/zene', 'path': '/zene'},
                ],
                'folders': [folderJson('2021 - Fekete tenger', '/zene/2021 - Fekete tenger')],
                'tracks': [trackJson(13, title: 'Interjú', no: 3)],
              },
          },
      '/api/browse/tracks': (_) => tracks,
      '/api/playlists': (_) => lists,
      'POST /api/playlists': (r) {
        final name = (jsonDecode(r.body) as Map)['name'] as String;
        if (lists.any((l) => l['name'] == name)) {
          return jsonResponse({'error': {'code': 'conflict', 'message': 'Ilyen nevű lista már van.'}}, 409);
        }
        final l = listJson(6, name, count: 0);
        lists = [...lists, l];
        return l;
      },
      '/api/playlists/5': (_) => {
            'playlist': listJson(5, 'Hi-Res esti válogatás'),
            'items': [
              {'itemId': 51, 'track': tracks[0]},
              {'itemId': 52, 'track': tracks[1]},
            ],
          },
      '/api/playlists/6': (_) => {'playlist': listJson(6, 'Autóba', count: 0), 'items': []},
      'POST /api/playlists/5/items': (_) => listJson(5, 'Hi-Res esti válogatás', count: 3),
      'POST /api/playlists/5/items/52/move': (_) => null,
      'DELETE /api/playlists/5/items/51': (_) => null,
      '/api/server': (_) => {'name': 'vela-01', 'version': '0.1.0', 'library': {'artists': 2, 'albums': 2, 'tracks': 4, 'totalBytes': 1}, 'transcoding': ['flac', 'opus256']},
      'POST /api/plays': (_) => null,
      '/api/discover': (_) => {
            'analyzed': 1204,
            'tracks': 1500,
            'mixes': [
              {'mood': 'calm', 'name': 'Nyugalom', 'artists': ['Lidia Mare', 'Kovács Trió', 'Szél Anna'], 'trackCount': 2},
              {'mood': 'energy', 'name': 'Energia', 'artists': ['Fekete tenger'], 'trackCount': 2},
            ],
            'because': {'album': albumJson(1), 'albums': [albumJson(2, title: 'Csendes órák', artist: 'Kovács Trió', quality: 'hires', format: 'FLAC 24/96')]},
            'rare': [],
          },
      '/api/mixes/calm': (_) => {'mood': 'calm', 'name': 'Nyugalom', 'tracks': [for (final t in tracks) suggestionJson(t, ['mood:calm'])]},
      'POST /api/mixes': (_) => {'tracks': [for (final t in tracks) suggestionJson(t, ['mood:energy'])]},
      'POST /api/radio': (_) => {'tracks': [suggestionJson(tracks[0], ['seed']), suggestionJson(tracks[1], ['tempo', 'key'])]},
      'POST /api/recommendations/continue': (_) => {'tracks': []},
      'POST /api/automix/plan': (_) => {
            'tempoMatch': true,
            'keyMatch': true,
            'skipAlbums': false,
            'length': 8,
            'transitions': [
              {'from': 11, 'to': 12, 'kind': 'mix', 'outAt': 900.5, 'inAt': 0.25, 'length': 8.0, 'fromBpm': 92.0, 'toBpm': 94.0, 'syncBpm': 94.0, 'fromKey': '8A', 'toKey': '9A'},
            ],
          },
      '/api/search': (_) => {'artists': [], 'albums': [], 'tracks': [tracks[0]]},
      '/api/connect/devices': (_) => {'enabled': connectOn, 'devices': [], 'active': null},
      '/api/tracks/11/lyrics': (_) => {
            'source': 'file',
            'synced': true,
            'instrumental': false,
            'lines': [
              {'ms': 0, 'text': 'Lassan süllyed a part'},
              {'ms': 8000, 'text': 'a hullámok alatt'},
            ],
          },
    });

Map<String, Object?> videoJson(int id, String title, {String artist = 'Lidia Mare', String kind = 'klip', int chapters = 0}) => {
      'id': id,
      'title': title,
      'artist': artist,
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

Future<void> pumpShell(WidgetTester tester, {Uri? url, Map<String, Object> prefs = const {}, bool asio = true}) async {
  tester.view.physicalSize = const Size(1440, 1000);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  SharedPreferencesAsyncPlatform.instance = InMemorySharedPreferencesAsync.withData({...prefs});
  final p = await tester.runAsync(() => SharedPreferencesWithCache.create(cacheOptions: const SharedPreferencesWithCacheOptions()));
  engines = [];
  lists = [listJson(5, 'Hi-Res esti válogatás')];
  server = library();
  channel = FakeConnectChannel();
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
    connectChannelProvider.overrideWithValue((_) async => channel),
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

/// Néhány képkocka: a (dupla kattintásra is figyelő) koppintás, az áttűnés és a betöltés.
Future<void> settle(WidgetTester tester) async {
  for (var i = 0; i < 6; i++) {
    await tester.pump(const Duration(milliseconds: 100));
  }
}

void main() {
  testWidgets('felfedezés: napi mix, rádió kereséssel, hangulat és tempó szerinti mix', (tester) async {
    await pumpShell(tester);
    await tapAndSettle(tester, find.descendant(of: find.byType(Sidebar), matching: find.text('Felfedezés')));
    await settle(tester);
    expect(find.text('Elemezve: 1\u00A0204 dal'), findsOneWidget);
    expect(find.text('Nyugalom'), findsOneWidget);
    expect(find.text('Lidia Mare, Kovács Trió és mások'), findsOneWidget);
    expect(find.text('Mert sokat hallgattad: Fekete tenger'), findsOneWidget);
    expect(find.text('Ritkán hallgatott kincsek'), findsNothing);

    // Napi mix: az okokkal kerül a sorba.
    await tester.tap(find.text('Nyugalom'));
    await settle(tester);
    expect(engine.calls.last, 'load 2 0');
    var st = container.read(playerProvider);
    expect(st.from?.name, 'Napi mix: Nyugalom');
    expect(reasonLabels(st.queue.first.suggestion!), ['azonos hangulat: nyugodt', '92 BPM · 8A']);

    // Végtelen rádió a keresőből.
    final field = find.descendant(of: find.byType(DiscoverPage), matching: find.byType(TextField));
    await tester.enterText(field, 'part');
    await tester.pump(const Duration(milliseconds: 300));
    await settle(tester);
    await tester.tap(find.textContaining('Dal · Lidia Mare', findRichText: true));
    await settle(tester);
    st = container.read(playerProvider);
    expect(st.from?.name, 'Partvonal rádió');
    expect(st.from?.isRadio, isTrue);
    expect(jsonDecode(server.requests.lastWhere((r) => r.url.path == '/api/radio').body), containsPair('trackId', 11));

    // Hangulat és tempó.
    await tester.tap(find.text('Pörgős'));
    await tester.pump();
    expect(find.text('115–150 BPM'), findsOneWidget);
    await tester.tap(find.text('Mix készítése'));
    await settle(tester);
    expect(jsonDecode(server.requests.lastWhere((r) => r.url.path == '/api/mixes').body), {'mood': 'energy', 'bpmMin': 115.0, 'bpmMax': 150.0, 'limit': 40});
    expect(container.read(playerProvider).from?.name, 'Pörgős · 115–150 BPM');
  });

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

    await tester.tap(find.descendant(of: find.byType(AlbumPage), matching: find.byType(VelaPlayButton)).first);
    await tester.pump();
    expect(engine.serverToken, 'tok-1');
    expect(engine.loaded, [
      'http://vela.local:8080/api/tracks/11/stream',
      'http://vela.local:8080/api/tracks/12/stream',
    ]);
    expect(container.read(playerProvider).from?.name, 'Fekete tenger');
    expect(tester.takeException(), isNull);
  });

  testWidgets('videók: kiemelt koncert, klipek; a lejátszó a hangot a motorral játssza, a számokra ugrik', (tester) async {
    await pumpShell(tester);
    await tester.tap(find.descendant(of: find.byType(Sidebar), matching: find.text('Videók')).first);
    await settle(tester);
    expect(find.byType(VideosPage), findsOneWidget);
    expect(find.text('KONCERT · 2 SZÁM · 1080p'), findsOneWidget);
    expect(find.text('Klipek'), findsOneWidget);
    expect(find.text('Koncertek'), findsOneWidget);

    await tester.tap(find.text('Lejátszás'));
    await settle(tester);
    // A videó a Most szólban szól (nem külön oldalon).
    expect(container.read(nowPlayingOpenProvider), isTrue);
    final now = find.byType(VideoNowPlaying);
    expect(now, findsOneWidget);
    expect(engine.loaded, ['http://vela.local:8080/api/videos/3/audio']);
    expect(container.read(playerProvider).current?.video?.id, 3);
    // Egyetlen idősáv: lent a lejátszósávban, számonként felosztva; a Most szólban nincs.
    expect(find.descendant(of: find.byType(PlayerBar), matching: find.byType(VelaChapterSeekBar)), findsOneWidget);
    expect(find.descendant(of: now, matching: find.byType(VelaChapterSeekBar)), findsNothing);
    expect(find.descendant(of: now, matching: find.text('1080p · SDR')), findsOneWidget);
    expect(find.descendant(of: now, matching: find.text('FLAC 5.1 · 24/48')), findsOneWidget);
    for (final t in ['Következik', 'Számok', 'Közreműködők']) {
      expect(find.descendant(of: now, matching: find.text(t)), findsWidgets, reason: 'a jobb panel fülei');
    }
    expect(find.descendant(of: now, matching: find.text('24/96')), findsOneWidget, reason: 'a zenetárbeli szám minősége');
    expect(find.descendant(of: now, matching: find.text('Lekicsinyítés')), findsOneWidget);

    // A koncert második számára ugrik; a cím a most szóló szám.
    await tester.tap(find.descendant(of: now, matching: find.text('Világítótorony')));
    await settle(tester);
    expect(engine.calls.last, 'seek 300');
    engine.emit(const PositionChanged(index: 0, secs: 301));
    await settle(tester);
    expect(find.descendant(of: now, matching: find.text('2/2 · Élő a Partvonalon')), findsOneWidget);

    // Közreműködők fül, majd lekicsinyítés: a videó a lejátszósávban szól tovább.
    await tester.tap(find.descendant(of: now, matching: find.text('Közreműködők')));
    await settle(tester);
    expect(find.descendant(of: now, matching: find.text('Koncertfelvétel')), findsOneWidget);
    await tester.tap(find.descendant(of: now, matching: find.text('Lekicsinyítés')));
    await settle(tester);
    expect(container.read(nowPlayingOpenProvider), isFalse);
    expect(container.read(playerProvider).current?.video?.id, 3);

    // A videó hangja nem „meghallgatott szám”.
    engine.emit(const PositionChanged(index: 0, secs: 400));
    await settle(tester);
    expect(server.requests.where((r) => r.url.path == '/api/plays'), isEmpty);
    expect(tester.takeException(), isNull);
  });

  testWidgets('dalszöveg: a lejátszósávról nyílik, forrással és késleltetéssel; újra megnyomva vissza', (tester) async {
    await pumpShell(tester);
    container.read(playerProvider.notifier).playTracks([for (final t in tracks) api.Track.fromJson(t)]);
    engine.emit(const PositionChanged(index: 0, secs: 9));
    await tester.pump();
    await tester.tap(find.descendant(of: find.byType(PlayerBar), matching: find.byTooltip('Dalszöveg')));
    await settle(tester);
    expect(find.byType(LyricsPage), findsOneWidget);
    expect(find.text('Szinkronizált · .lrc a mappából'), findsOneWidget);
    expect(find.text('a hullámok alatt'), findsOneWidget);

    await tester.tap(find.byTooltip('A szöveg fél másodperccel később'));
    await settle(tester);
    expect(find.text('Késleltetés +0,5 s'), findsOneWidget);
    expect(container.read(preferencesProvider).getInt('lyrics.offset.11'), 500);

    await tester.tap(find.descendant(of: find.byType(PlayerBar), matching: find.byTooltip('Dalszöveg')));
    await settle(tester);
    expect(find.byType(LyricsPage), findsNothing);
    expect(container.read(navProvider).current, const HomeDest());
    expect(tester.takeException(), isNull);
  });

  testWidgets('meghallgatás: 30 mp után jelenti a szervernek, egyszer; a kezdőlap frissül', (tester) async {
    await pumpShell(tester);
    final homes = server.requests.where((r) => r.url.path == '/api/home').length;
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
    await tester.pump();
    expect(server.requests.where((r) => r.url.path == '/api/home').length, homes + 1, reason: 'a „Folytasd” az új számot mutatja');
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

  testWidgets('előadók: rács, kezdőbetűk; az előadó oldala, lejátszás és keverés', (tester) async {
    await pumpShell(tester);
    await tapAndSettle(tester, find.descendant(of: find.byType(Sidebar), matching: find.text('Előadók')));
    expect(find.byType(ArtistsPage), findsOneWidget);
    expect(find.text('2 előadó'), findsOneWidget);
    expect(find.text('Kovács Trió'), findsOneWidget);
    expect(find.text('L'), findsOneWidget, reason: 'betű szerinti ugrás');

    await tester.tap(find.text('Lidia Mare'));
    await settle(tester);
    expect(find.byType(ArtistPage), findsOneWidget);
    expect(find.textContaining('ELŐADÓ ·'), findsOneWidget);
    expect(find.descendant(of: find.byType(ArtistPage), matching: find.text('Top 5')), findsOneWidget);
    expect(find.text('az előadó legnépszerűbb számai'), findsOneWidget);
    expect(find.text('Rádió'), findsOneWidget);
    // Külön szakaszban az albumok, a koncertalbumok, az EP-k és kislemezek (a dalok alatt).
    // Egérgörgővel (a sorok húzhatók, húzással nem görget).
    for (var i = 0; i < 30 && find.text('EP-k és kislemezek').evaluate().isEmpty; i++) {
      await tester.sendEventToBinding(PointerScrollEvent(position: tester.getCenter(find.byType(ArtistPage)), scrollDelta: const Offset(0, 300)));
      await tester.pump();
    }
    await tester.ensureVisible(find.text('EP-k és kislemezek'));
    await settle(tester);
    expect(find.descendant(of: find.byType(ArtistPage), matching: find.text('Albumok')), findsOneWidget);
    expect(find.text('Koncertalbumok'), findsOneWidget);
    expect(find.text('EP-k és kislemezek'), findsOneWidget);
    expect(tester.getTopLeft(find.text('Koncertalbumok')).dy, lessThan(tester.getTopLeft(find.text('EP-k és kislemezek')).dy));
    expect(tester.getTopLeft(find.text('Élő a Müpában')).dy, greaterThan(tester.getTopLeft(find.text('Koncertalbumok')).dy));
    for (var i = 0; i < 30 && find.textContaining('ELŐADÓ ·').evaluate().isEmpty; i++) {
      await tester.sendEventToBinding(PointerScrollEvent(position: tester.getCenter(find.byType(ArtistPage)), scrollDelta: const Offset(0, -300)));
      await tester.pump();
    }
    await tester.ensureVisible(find.textContaining('ELŐADÓ ·'));
    await settle(tester);
    await tester.tap(find.descendant(of: find.byType(ArtistPage), matching: find.text('Lejátszás')));
    await tester.pump();
    expect(engine.loaded, hasLength(2));
    expect(container.read(playerProvider).from?.name, 'Lidia Mare');
    await tester.tap(find.descendant(of: find.byType(ArtistPage), matching: find.text('Keverve')));
    await tester.pump();
    expect(container.read(playerProvider).shuffle, isTrue);
    expect(tester.takeException(), isNull);
  });

  testWidgets('Gyűjteményem: fülsor a gyűjtemény nézetei fölött, fülről fülre vált', (tester) async {
    await pumpShell(tester);
    await tapAndSettle(tester, find.descendant(of: find.byType(Sidebar), matching: find.text('GYŰJTEMÉNYEM')));
    expect(container.read(navProvider).current, const AlbumsDest());
    expect(find.byType(CollectionFrame), findsOneWidget);
    await tapAndSettle(tester, find.descendant(of: find.byType(CollectionFrame), matching: find.text('Előadók')).first);
    expect(container.read(navProvider).current, const ArtistsDest());
    expect(find.byType(ArtistsPage), findsOneWidget);
    // Egy előadó oldalán már nincs fülsor.
    await tester.tap(find.text('Lidia Mare'));
    await settle(tester);
    expect(find.byType(CollectionFrame), findsNothing);
    expect(tester.takeException(), isNull);
  });

  testWidgets('keresés: Legjobb, Számok, Listák, Videók fülek; a videók és a listák is találnak', (tester) async {
    await pumpShell(tester);
    container.read(navProvider.notifier).go(const SearchDest('por'));
    await settle(tester);
    expect(find.byType(SearchPage), findsOneWidget);
    for (final t in ['Legjobb', 'Számok', 'Albumok', 'Előadók', 'Listák', 'Videók']) {
      expect(find.descendant(of: find.byType(SearchPage), matching: find.textContaining(t, findRichText: true)), findsWidgets, reason: t);
    }
    // A „por” a Porvihar videót találja (ékezet- és kisbetű-függetlenül).
    await tester.tap(find.descendant(of: find.byType(SearchPage), matching: find.textContaining('Videók', findRichText: true)).first);
    await settle(tester);
    expect(find.descendant(of: find.byType(SearchPage), matching: find.byType(VideoCard)), findsOneWidget);
    expect(find.text('Porvihar'), findsOneWidget);

    container.read(navProvider.notifier).go(const SearchDest('ESTI'));
    await settle(tester);
    await tester.tap(find.descendant(of: find.byType(SearchPage), matching: find.textContaining('Listák', findRichText: true)).first);
    await settle(tester);
    expect(find.textContaining('Lista · ', findRichText: true), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('mappák: figyelt mappa, almappa, fájlok, a mappa lejátszása', (tester) async {
    await pumpShell(tester);
    await tapAndSettle(tester, find.descendant(of: find.byType(Sidebar), matching: find.text('Mappák')));
    expect(find.text('1 figyelt mappa'), findsOneWidget);
    await tapAndSettle(tester, find.text('zene'));
    expect(find.text('2021 - Fekete tenger'), findsOneWidget);
    expect(find.text('FÁJLOK EBBEN A MAPPÁBAN'), findsOneWidget);
    expect(find.text('03 Interjú.dsf'), findsOneWidget);
    await tapAndSettle(tester, find.text('Mappa lejátszása'));
    expect(server.requests.where((r) => r.url.path == '/api/browse/tracks'), hasLength(1));
    expect(engine.loaded, hasLength(2));
    expect(container.read(playerProvider).from?.kind, 'mappa');
    expect(tester.takeException(), isNull);
  });

  testWidgets('új lista: foglalt névnél elnémuló hullám, aztán létrejön és megnyílik', (tester) async {
    await pumpShell(tester);
    await tapAndSettle(tester, find.descendant(of: find.byType(Sidebar), matching: find.text('Lejátszási listák')));
    expect(find.byType(PlaylistsPage), findsOneWidget);
    expect(find.text('1 saját lista'), findsOneWidget);
    expect(find.text('Neked készült'), findsOneWidget);
    expect(find.text('Kedvenc dalok'), findsWidgets);

    await tapAndSettle(tester, find.widgetWithText(FilledButton, 'Új lista'));
    expect(find.text('Új lejátszási lista'), findsOneWidget);
    final field = find.descendant(of: find.byType(Dialog), matching: find.byType(TextField));
    await tester.enterText(field, 'Hi-Res esti válogatás');
    await tapAndSettle(tester, find.text('Létrehozás'));
    expect(find.text('Ilyen nevű lista már van.'), findsOneWidget);

    await tester.enterText(field, 'Autóba');
    await tapAndSettle(tester, find.text('Létrehozás'));
    await settle(tester);
    expect(container.read(navProvider).current, const PlaylistDest(6));
    expect(find.text('A lista üres'), findsOneWidget);
    expect(find.descendant(of: find.byType(Sidebar), matching: find.text('Autóba')), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('lista oldala: húzással rendezés, eltávolítás jobb klikkel és visszavonás', (tester) async {
    await pumpShell(tester);
    container.read(navProvider.notifier).go(const PlaylistDest(5));
    await settle(tester);
    expect(find.byType(PlaylistPage), findsOneWidget);
    expect(find.text('LEJÁTSZÁSI LISTA'), findsOneWidget);

    // A második sor fogantyúja az első fölé.
    final handle = find.bySemanticsLabel('Áthelyezés húzással').last;
    final g = await tester.startGesture(tester.getCenter(handle));
    await tester.pump();
    for (var i = 0; i < 8; i++) {
      await g.moveBy(const Offset(0, -10));
      await tester.pump();
    }
    await g.up();
    await tester.pump();
    final move = server.requests.lastWhere((r) => r.url.path.endsWith('/move'));
    expect(move.url.path, '/api/playlists/5/items/52/move');
    expect(jsonDecode(move.body), {'position': 0});

    // Jobb klikk a „Partvonal”-on: eltávolítás, majd visszavonás.
    await tester.tap(find.text('Partvonal'), buttons: kSecondaryButton);
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 200));
    await tapAndSettle(tester, find.text('Eltávolítás a listáról'));
    expect(server.requests.lastWhere((r) => r.method == 'DELETE').url.path, '/api/playlists/5/items/51');
    expect(find.text('Partvonal'), findsNothing);
    await tapAndSettle(tester, find.text('Visszavonás'));
    final undo = server.requests.lastWhere((r) => r.method == 'POST' && r.url.path == '/api/playlists/5/items');
    expect(jsonDecode(undo.body), {'trackIds': [11], 'position': 1});
    expect(tester.takeException(), isNull);
  });

  testWidgets('számlista: kattintásra kijelöl, másikra kattintva átkerül; Esc törli, dupla kattintás játszik', (tester) async {
    await pumpShell(tester);
    await tapAndSettle(tester, find.text('Album megnyitása'));
    await settle(tester);
    Finder row(String title) => find.ancestor(of: find.descendant(of: find.byType(AlbumPage), matching: find.text(title)).first, matching: find.byType(TrackRow));
    State<StatefulWidget> stateOf(String title) => tester.state(row(title));

    await tester.tap(find.descendant(of: find.byType(AlbumPage), matching: find.text('Partvonal')).first);
    await tester.pump(const Duration(milliseconds: 400));
    expect(container.read(selectedRowProvider), stateOf('Partvonal'));
    await tester.tap(find.descendant(of: find.byType(AlbumPage), matching: find.text('Só és szél')).first);
    await tester.pump(const Duration(milliseconds: 400));
    expect(container.read(selectedRowProvider), stateOf('Só és szél'));
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pump();
    expect(container.read(selectedRowProvider), isNull);
    expect(engine.loaded, isEmpty, reason: 'egy kattintás nem játszik');
    expect(tester.takeException(), isNull);
  });

  testWidgets('Most szól: a lemez címkéje a mostani borító, akkor is, ha a borító a kicsúszás közben érkezik', (tester) async {
    await pumpShell(tester);
    final a = MemoryImage(_png);
    final b = MemoryImage(Uint8List.fromList([..._png]));
    final first = QueueItem.server('/api/tracks/11/stream', api.Track.fromJson(trackJson(11, title: 'Partvonal')));
    final second = QueueItem.server('/api/tracks/21/stream', api.Track.fromJson(trackJson(21, title: 'Sós szél', albumId: 2)));
    Widget record(QueueItem item, ImageProvider? cover) => UncontrolledProviderScope(
          container: container,
          child: MaterialApp(home: Scaffold(body: Center(child: Record(item: item, cover: cover, size: 300)))),
        );
    Finder labelImage() => find.descendant(of: find.byType(RotationTransition), matching: find.byType(Image));

    await tester.pumpWidget(record(first, a));
    await tester.pump(const Duration(seconds: 1));
    expect(tester.widget<Image>(labelImage()).image, a);
    // Számváltás: a felület még az előző borítót adja; a lemez visszacsúszik, majd kifelé indul.
    await tester.pumpWidget(record(second, a));
    await tester.pump(const Duration(milliseconds: 400));
    await tester.pump(const Duration(milliseconds: 100));
    // A borító a kicsúszás közben érkezik: a címke ezt mutassa, ne az előzőt.
    await tester.pumpWidget(record(second, b));
    await tester.pump(const Duration(seconds: 1));
    expect(tester.widget<Image>(labelImage()).image, b);
  });

  testWidgets('lejátszósáv: az albumra mutatva aláhúzás és kártya, elmozdulva eltűnik, kattintásra az album', (tester) async {
    await pumpShell(tester);
    await tapAndSettle(tester, find.text('Album megnyitása'));
    await settle(tester);
    await tester.tap(find.descendant(of: find.byType(AlbumPage), matching: find.byType(VelaPlayButton)).first);
    await tester.pump();
    engine.emit(const StateChanged(PlaybackState.playing));
    await tester.pump(const Duration(milliseconds: 300));

    final link = find.descendant(of: find.byType(PlayerBar), matching: find.text('Fekete tenger'));
    expect(link, findsOneWidget);
    final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
    addTearDown(mouse.removePointer);
    await mouse.addPointer(location: Offset.zero);
    await mouse.moveTo(tester.getCenter(link));
    await tester.pump(const Duration(milliseconds: 500));
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.byType(AlbumHoverCard), findsOneWidget);
    expect(find.text('Partvonal · most szól'), findsOneWidget);
    expect(find.text('Album megnyitása'), findsWidgets);

    await mouse.moveTo(Offset.zero);
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.byType(AlbumHoverCard), findsNothing);

    await tester.tap(link);
    await settle(tester);
    expect(container.read(navProvider).current, const AlbumDest(1));
    expect(tester.takeException(), isNull);
  });

  for (final online in [false, true]) {
    testWidgets('lejátszósáv: előadókártya ${online ? 'a Wikipédia leírásával és képével' : 'online adat nélkül a zenetárból'}', (tester) async {
      artistInfoOn = online;
      for (final t in tracks) {
        t['artistId'] = 31;
      }
      addTearDown(() {
        artistInfoOn = false;
        for (final t in tracks) {
          t.remove('artistId');
        }
      });
      await pumpShell(tester);
      await tapAndSettle(tester, find.text('Album megnyitása'));
      await settle(tester);
      await tester.tap(find.descendant(of: find.byType(AlbumPage), matching: find.byType(VelaPlayButton)).first);
      await tester.pump();
      engine.emit(const StateChanged(PlaybackState.playing));
      await tester.pump(const Duration(milliseconds: 300));

      final link = find.descendant(of: find.byType(PlayerBar), matching: find.text('Lidia Mare'));
      expect(link, findsOneWidget);
      final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
      addTearDown(mouse.removePointer);
      await mouse.addPointer(location: Offset.zero);
      await mouse.moveTo(tester.getCenter(link));
      await tester.pump(const Duration(milliseconds: 500));
      await tester.pump(const Duration(milliseconds: 100));
      final card = find.byType(ArtistHoverCard);
      expect(card, findsOneWidget);
      Finder inCard(String text) => find.descendant(of: card, matching: find.text(text));
      expect(inCard('3 album'), findsOneWidget);
      expect(inCard('Ugrás az előadóhoz'), findsOneWidget);
      // A kártya fejléce: a Wikipédia képe, ha van, különben az előadó (első album) borítója.
      final detail = container.read(artistDetailProvider(31)).value;
      final info = container.read(artistInfoProvider(31)).value;
      expect(ArtistHoverCard.coverOf(detail, info), online ? 'wiki1' : 'c1');
      if (online) {
        expect(inCard('Lidia Mare magyar dzsesszénekesnő. Első lemeze 2021-ben jelent meg.'), findsOneWidget);
        expect(inCard('Leírás: Wikipédia (CC BY-SA) · Kép: Wikimedia Commons'), findsOneWidget);
        for (final fact in ['Magyarország', 'sz. 1990', 'Dzsessz']) {
          expect(inCard(fact), findsOneWidget);
        }
        expect(inCard('2021'), findsNothing, reason: 'az alakulás éve az albumok évei helyett');
      } else {
        expect(find.descendant(of: card, matching: find.textContaining('Wikipédia')), findsNothing);
        expect(inCard('2021'), findsOneWidget, reason: 'az albumok évei');
      }

      await mouse.moveTo(Offset.zero);
      await tester.pump(const Duration(milliseconds: 300));
      expect(find.byType(ArtistHoverCard), findsNothing);
      expect(tester.takeException(), isNull);
    });
  }

  testWidgets('jobb klikkes menü: következőként, a sorhoz (Q), listához', (tester) async {
    await pumpShell(tester);
    await tapAndSettle(tester, find.text('Album megnyitása'));
    await settle(tester);
    await tester.tap(find.descendant(of: find.byType(AlbumPage), matching: find.byType(VelaPlayButton)).first);
    await tester.pump();
    engine.emit(const StateChanged(PlaybackState.playing));
    await tester.pump();

    Future<void> menuOn(String title) async {
      await tester.tap(find.descendant(of: find.byType(AlbumPage), matching: find.text(title)).first, buttons: kSecondaryButton);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));
    }

    await menuOn('Só és szél');
    expect(find.text('Lejátszás következőként'), findsOneWidget);
    // A menü tetején a borító a menü szélességében, rajta a cím és az előadó.
    final poster = find.byWidgetPredicate((w) => w.runtimeType.toString() == '_Poster');
    expect(poster, findsOneWidget);
    expect(find.descendant(of: poster, matching: find.text('Lidia Mare · Fekete tenger')), findsOneWidget);
    expect(find.descendant(of: find.byType(MenuItemButton), matching: find.text('Fájlinformáció')), findsOneWidget);
    await tapAndSettle(tester, find.text('Lejátszás következőként'));
    expect(engine.calls.last, 'setUpcoming 0 2');
    expect([for (final q in container.read(playerProvider).queue) q.track!.id], [11, 12, 12]);

    await menuOn('Partvonal');
    await tester.sendKeyEvent(LogicalKeyboardKey.keyQ);
    await tester.pump(const Duration(milliseconds: 300));
    expect(engine.calls.last, 'append 1');

    await menuOn('Só és szél');
    await tester.tap(find.text('Hozzáadás listához'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));
    await tapAndSettle(tester, find.descendant(of: find.byType(MenuItemButton), matching: find.text('Hi-Res esti válogatás')));
    final add = server.requests.lastWhere((r) => r.method == 'POST' && r.url.path == '/api/playlists/5/items');
    expect((jsonDecode(add.body) as Map)['trackIds'], [12]);
    expect(container.read(toastProvider)?.text, 'Hozzáadva a listához');
    expect(find.textContaining('Hozzáadva a listához'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('Automix: gomb a lejátszósávon (Ctrl+A), átmenetek a sorban, átúsztatás a Most szólban', (tester) async {
    await pumpShell(tester);
    container.read(playerProvider.notifier).playTracks([for (final t in tracks) api.Track.fromJson(t)]);
    const output = OutputFormat(rate: 96000, channels: 2, containerBits: 32, validBits: 24, dop: false, nativeDsd: false, shared: false);
    engine.emit(const TrackStarted(index: 0, path: 'x', source: flac2496, output: output, verdict: PathVerdict(bitPerfect: true, chipText: 'Bit-perfect', reasons: [])));
    await settle(tester);
    final pill = find.descendant(of: find.byType(PlayerBar), matching: find.text('Automix'));
    expect(pill, findsOneWidget);
    expect(server.requests.where((r) => r.url.path == '/api/automix/plan'), isEmpty, reason: 'alapból ki');

    await tester.tap(pill);
    await settle(tester);
    expect(container.read(automixSettingsProvider).on, isTrue);
    expect(container.read(preferencesProvider).getBool('player.automix'), isTrue);
    expect(container.read(toastProvider)?.text, 'Automix bekapcsolva');
    expect(engine.transitions.single.outAt, 900.5);

    // Ctrl+A ki, majd újra be.
    Future<void> ctrlA() async {
      await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
      await tester.sendKeyEvent(LogicalKeyboardKey.keyA);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
      await settle(tester);
    }

    await ctrlA();
    expect(container.read(automixSettingsProvider).on, isFalse);
    expect(engine.calls.last, 'transitions 0');
    await ctrlA();
    expect(container.read(automixSettingsProvider).on, isTrue);

    // A sor: Automix-kártya és az átmenet a következő számra.
    await tester.tap(find.descendant(of: find.byType(PlayerBar), matching: find.byTooltip('Lejátszási sor')));
    await settle(tester);
    expect(find.text('DJ-szerű átmenetek tempó és hangnem szerint'), findsOneWidget);
    expect(find.text('8 mp átúsztatás · 92 → 94 BPM · 8A → 9A'), findsOneWidget);
    expect(find.text('Albumon belül kikapcsol: ki'), findsOneWidget);
    expect(find.text('92 BPM · 8A'), findsOneWidget);
    await tester.tap(find.byTooltip('Bezárás (Esc)'));
    await settle(tester);

    // A Most szól: mikor úsztat át, majd az átmenet maga.
    container.read(nowPlayingOpenProvider.notifier).open();
    await settle(tester);
    expect(find.text('Automix 15:00-kor átúsztat · Só és szél', findRichText: true), findsOneWidget);
    engine.emit(const TransitionStarted(from: 0, to: 1, secs: 8));
    engine.emit(const TrackStarted(index: 1, path: 'x', source: flac2496, output: output, verdict: PathVerdict(bitPerfect: false, chipText: 'Automix · PCM', reasons: ['Automix · PCM'])));
    engine.emit(const PositionChanged(index: 1, secs: 4.25));
    await settle(tester);
    expect(find.text('Átúsztatás'), findsOneWidget);
    expect(find.text('4 / 8 mp · 92 → 94 BPM · 8A → 9A'), findsOneWidget);
    expect(find.text('Automix · PCM'), findsWidgets);
    await tester.tap(find.text('Átmenet kihagyása'));
    expect(engine.calls.last, 'seek 4');
    engine.emit(const PathChanged(index: 1, verdict: PathVerdict(bitPerfect: true, chipText: 'Bit-perfect', reasons: [])));
    await settle(tester);
    expect(find.text('Átúsztatás'), findsNothing);
    expect(find.text('Automix · PCM'), findsNothing);

    // Bezárás: a Most szól lecsúszik, nem marad ott állóképként a zenetár fölött.
    container.read(nowPlayingOpenProvider.notifier).close();
    await settle(tester);
    expect(tester.getTopLeft(find.byType(NowPlayingPage)).dy, greaterThanOrEqualTo(1000));
    container.read(nowPlayingOpenProvider.notifier).open();
    await settle(tester);
    expect(tester.getTopLeft(find.byType(NowPlayingPage)).dy, 0);
    expect(tester.takeException(), isNull);
  });

  testWidgets('Automix beállításai: ki/be, átmenet hossza, őszinte jelút-leírás', (tester) async {
    await pumpShell(tester, prefs: {'player.automix': true, 'player.automixLength': 12});
    await openSettings(tester);
    await tapAndSettle(tester, find.text('Automix és keverés'));
    expect(find.text('12 mp'), findsOneWidget);
    expect(find.textContaining('Automix · PCM', findRichText: true), findsOneWidget);
    await tester.tap(find.byTooltip('Automix kikapcsolása'));
    await settle(tester);
    expect(container.read(automixSettingsProvider).on, isFalse);
    expect(container.read(preferencesProvider).getBool('player.automix'), isFalse);
    expect(tester.takeException(), isNull);
  });

  testWidgets('Connect: eszközgomb, panel, átadás a Nappali PC-re, távirányítás, visszavétel', (tester) async {
    connectOn = true;
    addTearDown(() => connectOn = false);
    await pumpShell(tester);
    await settle(tester);
    Map<String, Object?> dev(int id, String name, {bool online = true, String platform = 'windows'}) =>
        {'id': id, 'name': name, 'platform': platform, 'online': online, 'output': id == 9 ? 'Topping G5 · USB' : null, 'lastSeenAt': '2026-12-10T10:00:00Z'};
    channel.receive({
      'type': 'welcome',
      'device': 7,
      'active': null,
      'devices': [dev(7, 'Dolgozószoba PC'), dev(9, 'Nappali PC'), dev(11, 'Anna telefonja', online: false, platform: 'android')],
    });
    await settle(tester);
    expect(channel.sent.first['type'], 'hello');

    container.read(playerProvider.notifier).playTracks([for (final t in tracks) api.Track.fromJson(t)]);
    engine.emit(const StateChanged(PlaybackState.playing));
    await settle(tester);
    final pill = find.descendant(of: find.byType(PlayerBar), matching: find.bySemanticsLabel('Lejátszás eszközön: Dolgozószoba PC'));
    expect(pill, findsOneWidget);

    await tester.tap(pill);
    await settle(tester);
    expect(find.text('Lejátszás itt'), findsOneWidget);
    expect(find.text('Vela Connect · 2 eszköz a hálózaton'), findsOneWidget);
    expect(find.text('Ez a gép'), findsOneWidget);
    expect(find.text('Vela Windows · Topping G5 · USB'), findsOneWidget);
    expect(find.text('offline'), findsOneWidget);
    expect(find.textContaining('Vela Android · utoljára'), findsOneWidget);

    await tester.tap(find.text('Nappali PC'));
    await tester.pump();
    expect(channel.last('transfer'), {'type': 'transfer', 'from': 7, 'to': 9});

    // A szerver: a PC átvette; ez a gép a távirányítója lesz.
    channel.receive({'type': 'released', 'to': 9});
    channel.receive({'type': 'queue', 'device': 9, 'revision': 1, 'items': [for (final t in tracks) {'track': t}]});
    channel.receive({'type': 'state', 'device': 9, 'state': {'revision': 1, 'index': 0, 'positionMs': 3000, 'playing': true, 'format': 'DSF DSD128 · Bit-perfect'}});
    await settle(tester);
    await tester.tapAt(const Offset(5, 5));
    await settle(tester);
    expect(engine.calls, contains('stop'));
    expect(container.read(toastProvider)?.text, 'Most itt szól: Nappali PC');
    expect(find.text('Most itt szól: Nappali PC · ez a gép távirányítóként működik.'), findsOneWidget);
    expect(find.descendant(of: find.byType(PlayerBar), matching: find.text('Partvonal')), findsOneWidget);
    expect(find.descendant(of: find.byType(PlayerBar), matching: find.text('Nappali PC')), findsOneWidget, reason: 'a borostyán eszközgomb');

    // A lejátszósáv gombjai a PC-t vezérlik.
    await tester.tap(find.descendant(of: find.byType(PlayerBar), matching: find.byType(VelaPlayButton)));
    await tester.pump();
    final command = channel.last('command')!;
    expect((command['target'], (command['command'] as Map)['action']), (9, 'pause'));

    // Vissza erre a gépre.
    await tester.tap(find.text('Lejátszás ide'));
    await tester.pump();
    expect(channel.last('transfer'), {'type': 'transfer', 'from': 9, 'to': 7});
    channel.receive({'type': 'takeover', 'from': 9, 'tracks': tracks, 'index': 0, 'positionMs': 4000, 'playing': true});
    await settle(tester);
    expect(find.text('Most itt szól: Nappali PC · ez a gép távirányítóként működik.'), findsNothing);
    expect(container.read(toastProvider)?.text, 'Most ezen a gépen szól');
    expect(engine.calls, containsAllInOrder(['load 2 0', 'seek 4']));
    expect(tester.takeException(), isNull);
  });
}

/// 1×1-es PNG (a lemezcímke tesztjéhez).
final _png = Uint8List.fromList(const [
  0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, //
  0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, //
  0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
]);
