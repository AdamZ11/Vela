import 'dart:convert';
import 'dart:io';

import 'package:crypto/crypto.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:material_ui/material_ui.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:shared_preferences_platform_interface/in_memory_shared_preferences_async.dart';
import 'package:shared_preferences_platform_interface/shared_preferences_async_platform_interface.dart';
import 'package:vela/src/setup/installer.dart';
import 'package:vela/src/update/update.dart';
import 'package:vela/src/update/update_ui.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

import 'fakes.dart';

// Kitalált mintaadatok.
const a = r'E:\Zenetár\Lidia Mare\2021 - Fekete tenger\01 Partvonal.flac';
const b = r'E:\Zenetár\Lidia Mare\2021 - Fekete tenger\02 Só és szél.flac';

const _download = 'https://github.com/AdamZ11/Vela/releases/download';
final _installer = utf8.encode('Vela-telepítő (teszt)');

Map<String, Object?> release(String tag, {String? exeUrl, bool checksum = true, bool prerelease = false}) {
  final v = tag.substring(tag.indexOf('v') + 1);
  return {
    'tag_name': tag,
    'draft': false,
    'prerelease': prerelease,
    'html_url': 'https://github.com/AdamZ11/Vela/releases/tag/$tag',
    'published_at': '2026-12-20T10:00:00Z',
    'body': '## Újdonságok\n\n- **Dalszöveg** szavanként\n- Gyorsabb [Automix](https://example.com)\n\nKöszönjük!',
    'assets': [
      {'name': 'Vela-Setup-$v.exe', 'size': _installer.length, 'browser_download_url': exeUrl ?? '$_download/$tag/Vela-Setup-$v.exe'},
      if (checksum) {'name': 'Vela-Setup-$v.exe.sha256', 'size': 90, 'browser_download_url': '$_download/$tag/Vela-Setup-$v.exe.sha256'},
    ],
  };
}

/// A GitHub helyettesítője: a kiadások listája (a [latest] és az [others]), a telepítő és az
/// ellenőrzőösszege.
MockClient github(Map<String, Object?>? latest, {String? sum, List<Map<String, Object?>> others = const []}) => MockClient((req) async {
      final path = req.url.path;
      if (path == '/repos/AdamZ11/Vela/releases') {
        final list = [...others, ?latest];
        return http.Response.bytes(utf8.encode(jsonEncode(list)), 200);
      }
      if (path.endsWith('.exe')) return http.Response.bytes(_installer, 200);
      if (path.endsWith('.sha256')) return http.Response('${sum ?? sha256.convert(_installer)} *${path.split('/').last.replaceAll('.sha256', '')}\n', 200);
      return http.Response('nincs', 404);
    });

void main() {
  group('verzió', () {
    test('beolvasás és sorrend', () {
      expect(Version.parse('v1.2.3'), const Version(1, 2, 3));
      expect(Version.parse('0.1.0+1'), const Version(0, 1, 0));
      expect(Version.parse('1.0'), isNull);
      expect(Version.parse('0.2.0')! > Version.parse('0.1.9')!, isTrue);
      expect(Version.parse('0.10.0')! > Version.parse('0.9.0')!, isTrue);
      expect(Version.parse('1.0.0')! > Version.parse('1.0.0-rc.1')!, isTrue);
      expect(Version.parse('1.0.0-rc.2')! > Version.parse('1.0.0-rc.1')!, isTrue);
      expect(Version.parse('0.1.0')! > Version.parse('0.1.0')!, isFalse);
    });
  });

  group('GitHub-kiadások', () {
    test('csak a Windows-kiadásokat nézi (a szervert és az Androidot kihagyja)', () async {
      final client = UpdateClient(github(release('windows-v0.1.3'), others: [
        release('server-v9.0.0'),
        release('android-v9.0.0'),
        release('v0.1.2'),
        release('windows-v0.9.0', prerelease: true),
      ]));
      final r = (await client.latest())!;
      expect(r.version, const Version(0, 1, 3));
      expect(r.fileName, 'Vela-Setup-0.1.3.exe');
      // Régi címke (v0.1.2) is elfogadott, ha csak az van.
      expect((await UpdateClient(github(release('v0.1.2'))).latest())!.version, const Version(0, 1, 2));
    });

    test('a legújabb kiadás: telepítő és ellenőrzőösszeg', () async {
      final r = (await UpdateClient(github(release('v0.2.0'))).latest())!;
      expect(r.version, const Version(0, 2, 0));
      expect(r.fileName, 'Vela-Setup-0.2.0.exe');
      expect(r.checksum.path, endsWith('Vela-Setup-0.2.0.exe.sha256'));
      expect(r.size, _installer.length);
      expect(r.published, DateTime.utc(2026, 12, 20, 10));
    });

    test('idegen címre mutató telepítőt nem fogad el', () async {
      expect(await UpdateClient(github(release('v0.2.0', exeUrl: 'https://example.com/Vela-Setup-0.2.0.exe'))).latest(), isNull);
    });

    test('nincs kiadás, előzetes kiadás, hiányzó ellenőrzőösszeg: nincs frissítés', () async {
      expect(await UpdateClient(github(null)).latest(), isNull);
      expect(await UpdateClient(github(release('v0.2.0', prerelease: true))).latest(), isNull);
      expect(await UpdateClient(github(release('v0.2.0', checksum: false))).latest(), isNull);
    });

    test('letöltés: egyező SHA-256 mellett megmarad, eltérésnél törlődik', () async {
      final dir = Directory.systemTemp.createTempSync('vela-frissites-teszt');
      addTearDown(() => dir.deleteSync(recursive: true));
      final target = File('${dir.path}${Platform.pathSeparator}Vela-Setup-0.2.0.exe');

      final ok = UpdateClient(github(release('v0.2.0')));
      final progress = <int>[];
      await ok.download((await ok.latest())!, target, progress: (done, _) => progress.add(done));
      expect(target.readAsBytesSync(), _installer);
      expect(progress.last, _installer.length);

      final bad = UpdateClient(github(release('v0.2.0'), sum: 'ab' * 32));
      await expectLater(bad.download((await bad.latest())!, target), throwsA(isA<UpdateIntegrityError>()));
      expect(target.existsSync(), isFalse);
    });
  });

  test('a kiadás megjegyzéseinek pontjai', () {
    expect(releaseHighlights('## Újdonságok\n\n- **Dalszöveg** szavanként\n* Gyorsabb [Automix](https://x)\n\nKöszönjük!'), ['Dalszöveg szavanként', 'Gyorsabb Automix']);
    expect(releaseHighlights('# Cím\nElső sor\n\nMásodik sor'), ['Első sor', 'Második sor']);
    expect(releaseHighlights(''), isEmpty);
  });

  group('frissítő', () {
    late List<FakeEngine> engines;
    late List<List<String>> launched;

    Future<ProviderContainer> make(MockClient client, {InstallInfo? info = const InstallInfo(version: '0.1.0')}) async {
      SharedPreferencesAsyncPlatform.instance = InMemorySharedPreferencesAsync.withData({'update.auto': false});
      final prefs = await SharedPreferencesWithCache.create(cacheOptions: const SharedPreferencesWithCacheOptions());
      engines = [];
      launched = [];
      final c = ProviderContainer(overrides: [
        preferencesProvider.overrideWithValue(prefs),
        outputSettingsProvider.overrideWith(MemorySettings.new),
        automixSettingsProvider.overrideWith(MemoryAutomix.new),
        sessionProvider.overrideWith(() => FixedSession(const LoggedOut())),
        connectionProvider.overrideWith(QuietMonitor.new),
        mediaLibraryProvider.overrideWithValue(FakeLibrary({
          a: meta(a, title: 'Partvonal', artist: 'Lidia Mare', album: 'Fekete tenger', format: flac2496),
          b: meta(b, title: 'Só és szél', artist: 'Lidia Mare', album: 'Fekete tenger', format: flac2496),
        })),
        engineFactoryProvider.overrideWithValue(({deviceId, required hold, nativeDsd = true}) {
          final e = FakeEngine(deviceId: deviceId, hold: hold, nativeDsd: nativeDsd);
          engines.add(e);
          return e;
        }),
        updateClientProvider.overrideWithValue(UpdateClient(client)),
        installInfoProvider.overrideWithValue(info),
        updateCheckDelayProvider.overrideWithValue(Duration.zero),
        updateLauncherProvider.overrideWithValue((file, args) async => launched.add([file.path.split(Platform.pathSeparator).last, ...args])),
      ]);
      addTearDown(c.dispose);
      return c;
    }

    void started(int index, String path) {
      engines.last
        ..emit(TrackStarted(
          index: index,
          path: path,
          source: flac2496,
          output: const OutputFormat(rate: 96000, channels: 2, containerBits: 32, validBits: 24, dop: false, nativeDsd: false, shared: false),
          verdict: const PathVerdict(bitPerfect: true, chipText: 'Bit-perfect', reasons: []),
        ))
        ..emit(const StateChanged(PlaybackState.playing));
    }

    Future<void> settle() => Future<void>.delayed(const Duration(milliseconds: 10));

    test('keresés: újabb kiadás, vagy ez a legújabb', () async {
      var c = await make(github(release('v0.2.0')));
      await c.read(updateProvider.notifier).check(manual: true);
      expect(c.read(updateProvider).status, UpdateStatus.available);
      expect(c.read(updateProvider).release!.version, const Version(0, 2, 0));
      expect(c.read(updateProvider).pending, isTrue);

      c = await make(github(release('v0.1.0')));
      await c.read(updateProvider.notifier).check(manual: true);
      expect(c.read(updateProvider).status, UpdateStatus.upToDate);
      expect(c.read(updateProvider).pending, isFalse);
    });

    test('hálózati hiba kézi keresésnél látszik', () async {
      final c = await make(MockClient((_) async => throw const SocketException('nincs net')));
      await c.read(updateProvider.notifier).check(manual: true);
      expect(c.read(updateProvider).status, UpdateStatus.failed);
      expect(c.read(updateProvider).error, contains('GitHub'));
    });

    test('frissítés: letöltés, ellenőrzés, a telepítő frissítő módban indul', () async {
      final c = await make(github(release('v0.2.0')));
      final ctl = c.read(updateProvider.notifier);
      await ctl.check(manual: true);
      await ctl.install();
      expect(launched.single.take(3), ['Vela-Setup-0.2.0.exe', '--frissites', '--var']);
      expect(launched.single, containsAllInOrder(['--var', '$pid', '--hely']));
      expect(c.read(updateProvider).status, UpdateStatus.starting);
    });

    test('a dal végén: megvárja a következő számot', () async {
      final c = await make(github(release('v0.2.0')));
      await c.read(playerProvider.notifier).openPaths([a, b]);
      started(0, a);
      await settle();
      final ctl = c.read(updateProvider.notifier);
      expect(ctl.playingHere, isTrue);
      await ctl.check(manual: true);
      await ctl.install(atTrackEnd: true);
      expect(c.read(updateProvider).status, UpdateStatus.waiting);
      expect(launched, isEmpty);

      // Lemondja, majd újra kéri (a letöltött telepítő megmarad).
      ctl.cancel();
      expect(c.read(updateProvider).status, UpdateStatus.available);
      await ctl.install(atTrackEnd: true);
      expect(c.read(updateProvider).status, UpdateStatus.waiting);

      started(1, b);
      await settle();
      expect(launched.single.first, 'Vela-Setup-0.2.0.exe');
    });

    test('nem telepített példány: nem tölt le, csak megmutatja', () async {
      final c = await make(github(release('v0.2.0')), info: null);
      await c.read(updateProvider.notifier).check(manual: true);
      await c.read(updateProvider.notifier).install();
      expect(launched, isEmpty);
      expect(c.read(updateProvider).status, UpdateStatus.available);
    });

    testWidgets('jelzés a felső sávban, és a „Mi újság?” ablak', (tester) async {
      final c = await tester.runAsync(() => make(github(release('v0.2.0'))));
      await tester.pumpWidget(UncontrolledProviderScope(
        container: c!,
        child: MaterialApp(
          theme: VelaTheme.dark(),
          home: const Scaffold(body: Align(alignment: Alignment.topRight, child: UpdatePill())),
        ),
      ));
      expect(find.byType(UpdatePill), findsOneWidget);
      expect(find.textContaining('Új verzió'), findsNothing);

      await c.read(updateProvider.notifier).check(manual: true);
      await tester.pump();
      expect(find.text('Új verzió: 0.2.0'), findsOneWidget);

      await tester.tap(find.text('Új verzió: 0.2.0'));
      await tester.pump(const Duration(milliseconds: 400));
      expect(find.text('Mi újság?'), findsOneWidget);
      expect(find.text('Dalszöveg szavanként'), findsOneWidget);
      expect(find.text('Frissítés most'), findsOneWidget);
      expect(find.text('Később'), findsOneWidget);
    });
  });
}
