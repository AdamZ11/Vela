import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vela_core/testing.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart';

const files = ['/zene/1.flac', '/zene/2.flac', '/zene/3.flac', '/zene/4.flac', '/zene/5.flac'];

void main() {
  late ProviderContainer container;
  late List<FakeEngine> engines;

  setUp(() async {
    engines = [];
    container = ProviderContainer(overrides: [
      outputSettingsProvider.overrideWith(MemorySettings.new),
      sessionProvider.overrideWith(() => FixedSession(const LoggedOut())),
      connectionProvider.overrideWith(QuietMonitor.new),
      mediaLibraryProvider.overrideWithValue(FakeLibrary({for (final f in files) f: meta(f, format: flac2496)})),
      engineFactoryProvider.overrideWithValue(({deviceId, required hold, nativeDsd = true}) {
        final e = FakeEngine(deviceId: deviceId, hold: hold, nativeDsd: nativeDsd);
        engines.add(e);
        return e;
      }),
    ]);
    addTearDown(container.dispose);
    await container.read(playerProvider.notifier).openPaths(['/zene']);
  });

  List<String> upcoming() => [for (final q in container.read(playerProvider).upcoming) q.location];

  test('töltés: ugrás és tekerés után forog, amíg a pozíció nem lép; a régi hely nem ugrik vissza', () async {
    final engine = engines.single;
    final player = container.read(playerProvider.notifier);
    PlayerViewState st() => container.read(playerProvider);
    engine.emit(const StateChanged(PlaybackState.playing));
    await pumpEventQueue();
    expect(st().loading, isTrue, reason: 'betöltés után még nem szól');
    engine.emit(const PositionChanged(index: 0, secs: 0.3));
    await pumpEventQueue();
    expect(st().loading, isFalse);

    // Tekerés: a motor még a régi helyről jelez (a letöltés várat), a sáv a kért helyen marad.
    player.seek(const Duration(seconds: 90));
    expect((st().loading, st().position), (true, const Duration(seconds: 90)));
    engine.emit(const PositionChanged(index: 0, secs: 0.6));
    await pumpEventQueue();
    expect((st().loading, st().position), (true, const Duration(seconds: 90)));
    engine.emit(const Seeked(index: 0, secs: 90));
    engine.emit(const PositionChanged(index: 0, secs: 90));
    await pumpEventQueue();
    expect(st().loading, isTrue, reason: 'még nem lépett tovább');
    engine.emit(const PositionChanged(index: 0, secs: 90.25));
    await pumpEventQueue();
    expect((st().loading, st().position), (false, const Duration(microseconds: 90250000)));

    // Szünetben nem forog.
    player.next();
    engine.emit(const StateChanged(PlaybackState.paused));
    await pumpEventQueue();
    expect(st().loading, isFalse);
  });

  test('a sor betöltve, a szóló szám után a többi következik', () {
    expect(engines.single.calls.first, 'load 5 0');
    expect(upcoming(), files.sublist(1));
  });

  test('keverés: ugyanazok a számok más sorrendben, kikapcsolva vissza az eredeti', () {
    final player = container.read(playerProvider.notifier);
    player.setShuffle(true);
    expect(container.read(playerProvider).shuffle, isTrue);
    expect(upcoming().toSet(), files.sublist(1).toSet());
    expect(engines.single.calls.last, startsWith('setUpcoming 0 4'));
    player.setShuffle(false);
    expect(upcoming(), files.sublist(1));
  });

  test('eltávolítás és visszavonás, áthelyezés, ürítés', () {
    final player = container.read(playerProvider.notifier);
    final before = player.removeAt(2);
    expect(upcoming(), [files[1], files[3], files[4]]);
    player.restoreUpcoming(before);
    expect(upcoming(), files.sublist(1));
    player.moveUpcoming(0, 3);
    expect(upcoming(), [files[2], files[3], files[4], files[1]]);
    player.clearUpcoming();
    expect(upcoming(), isEmpty);
    expect(engines.single.upcoming, isEmpty);
  });

  test('a fájl címe a címkéből vagy a fájlnévből, a mappa neve', () {
    expect(trackTitle('/zene/Album/01 Dal.flac', null), '01 Dal');
    expect(trackTitle(r'E:\Zene\x.dsf', 'Cím'), 'Cím');
    expect(folderName(r'E:\Zenetár\Lidia Mare\2021 - Fekete tenger\01 Partvonal.dsf'), '2021 - Fekete tenger');
  });
}
