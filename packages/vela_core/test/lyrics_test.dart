import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:shared_preferences_platform_interface/in_memory_shared_preferences_async.dart';
import 'package:shared_preferences_platform_interface/shared_preferences_async_platform_interface.dart';
import 'package:vela_api/vela_api.dart' as api;
import 'package:vela_core/testing.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

const _lines = [api.LyricLine('Első sor', ms: 1000), api.LyricLine('Második sor', ms: 5000), api.LyricLine('Harmadik sor', ms: 9000)];

Map<String, Object?> _synced() => {
      'source': 'file',
      'synced': true,
      'instrumental': false,
      'lines': [
        {'ms': 1000, 'text': 'Első sor'},
        {'ms': 5000, 'text': 'Második sor'},
        {'ms': 9000, 'text': 'Harmadik sor'},
      ],
    };

const _style = LyricsStyle(size: 20, activeSize: 30);

void main() {
  test('az aktuális sor: az utolsó, ami már elkezdődött', () {
    expect(activeLyricLine(_lines, 500), -1);
    expect(activeLyricLine(_lines, 1000), 0);
    expect(activeLyricLine(_lines, 6000), 1);
    expect(activeLyricLine(_lines, 60000), 2);
    expect(activeLyricLine(const [], 1000), -1);
  });

  test('feliratok: forrás és késleltetés', () {
    const synced = api.Lyrics(source: api.LyricsSource.file, synced: true, lines: _lines);
    const plain = api.Lyrics(source: api.LyricsSource.lrclib, synced: false, lines: _lines);
    expect(lyricsLabel(synced), 'Szinkronizált · .lrc a mappából');
    expect(lyricsLabel(plain), 'Nem szinkronizált · LRCLIB');
    expect(lyricsLabel(synced, withSource: false), 'Szinkronizált');
    expect(lyricsOffsetLabel(0), '0 s');
    expect(lyricsOffsetLabel(500), '+0,5 s');
    expect(lyricsOffsetLabel(-1500), '−1,5 s');
  });

  test('a szerver 404 no_lyrics válasza: nincs dalszöveg', () async {
    final server = FakeServer({
      '/api/tracks/2/lyrics': (_) => jsonResponse({'error': {'code': 'no_lyrics', 'message': 'Nincs.'}}, 404),
      '/api/tracks/1/lyrics': (_) => _synced(),
    });
    final client = server.connect(serverUrl, token: 'tok-1');
    expect(await client.lyrics(2), isNull);
    final l = (await client.lyrics(1))!;
    expect(l.synced, isTrue);
    expect(l.lines[1].ms, 5000);
    // Ismeretlen szám: az hiba, nem „nincs szöveg”.
    expect(() => client.lyrics(99), throwsA(isA<api.ApiException>()));
  });

  group('nézet', () {
    late ProviderContainer container;
    late SharedPreferencesWithCache prefs;

    Future<void> pump(WidgetTester tester, int trackId) async {
      SharedPreferencesAsyncPlatform.instance = InMemorySharedPreferencesAsync.empty();
      prefs = (await tester.runAsync(() => SharedPreferencesWithCache.create(cacheOptions: const SharedPreferencesWithCacheOptions())))!;
      final server = FakeServer({
        '/api/tracks/1/lyrics': (_) => _synced(),
        '/api/tracks/2/lyrics': (_) => jsonResponse({'error': {'code': 'no_lyrics', 'message': 'Nincs.'}}, 404),
        '/api/tracks/3/lyrics': (_) => {'source': 'lrclib', 'synced': false, 'instrumental': true, 'lines': []},
      });
      final client = server.connect(serverUrl, token: 'tok-1');
      container = ProviderContainer(overrides: [
        preferencesProvider.overrideWithValue(prefs),
        outputSettingsProvider.overrideWith(MemorySettings.new),
        sessionProvider.overrideWith(() => FixedSession(LoggedIn(client: client, user: user, serverName: 'vela-01', sessionId: 7))),
        connectionProvider.overrideWith(QuietMonitor.new),
        engineFactoryProvider.overrideWithValue(({deviceId, required hold, nativeDsd = true}) => FakeEngine(deviceId: deviceId, hold: hold, nativeDsd: nativeDsd)),
      ]);
      addTearDown(container.dispose);
      await tester.runAsync(() => container.read(sessionProvider.future));
      await tester.pumpWidget(UncontrolledProviderScope(
        container: container,
        child: MaterialApp(
          theme: VelaTheme.dark(),
          home: Scaffold(body: LyricsView(trackId: trackId, style: _style)),
        ),
      ));
      await tester.runAsync(() => container.read(lyricsProvider(trackId).future));
      await tester.pumpAndSettle();
    }

    double sizeOf(WidgetTester tester, String text) =>
        tester.widget<RichText>(find.byWidgetPredicate((w) => w is RichText && w.text.toPlainText() == text)).text.style!.fontSize!;

    testWidgets('a lejátszás helyén lévő sor nagy, koppintásra odaugrik', (tester) async {
      await pump(tester, 1);
      final player = container.read(playerProvider.notifier);
      player.seek(const Duration(milliseconds: 6000));
      await tester.pumpAndSettle();
      expect(sizeOf(tester, 'Második sor'), 30);
      expect(sizeOf(tester, 'Első sor'), 20);

      await tester.tap(find.text('Harmadik sor'));
      await tester.pumpAndSettle();
      expect(container.read(playerProvider).position, const Duration(milliseconds: 9000));
      expect(sizeOf(tester, 'Harmadik sor'), 30);
    });

    testWidgets('a késleltetés számonként megmarad, és eltolja az aktuális sort', (tester) async {
      await pump(tester, 1);
      container.read(playerProvider.notifier).seek(const Duration(milliseconds: 9200));
      await tester.pumpAndSettle();
      expect(sizeOf(tester, 'Harmadik sor'), 30);

      await container.read(lyricsOffsetProvider(1).notifier).nudge(LyricsOffsetNotifier.step);
      await tester.pumpAndSettle();
      expect(prefs.getInt('lyrics.offset.1'), 500);
      expect(sizeOf(tester, 'Második sor'), 30);

      // A visszaállított késleltetés nem marad a beállítások közt.
      await container.read(lyricsOffsetProvider(1).notifier).nudge(-LyricsOffsetNotifier.step);
      expect(prefs.getInt('lyrics.offset.1'), isNull);
    });

    testWidgets('A+ / A− nagyítja a betűket, és megmarad', (tester) async {
      await pump(tester, 1);
      final scale = container.read(lyricsScaleProvider.notifier);
      await scale.grow();
      await tester.pumpAndSettle();
      expect(prefs.getDouble('lyrics.scale'), 1.15);
      expect(sizeOf(tester, 'Harmadik sor'), closeTo(23, 0.01));
      await scale.shrink();
      await scale.shrink();
      expect(container.read(lyricsScaleProvider), 0.9);
    });

    testWidgets('nincs dalszöveg', (tester) async {
      await pump(tester, 2);
      expect(find.text('Ehhez a számhoz nincs dalszöveg.'), findsOneWidget);
    });

    testWidgets('instrumentális szám', (tester) async {
      await pump(tester, 3);
      expect(find.text('Instrumentális szám – nincs szövege.'), findsOneWidget);
    });
  });
}
