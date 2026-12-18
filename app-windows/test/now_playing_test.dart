import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela/src/now_playing/now_playing_page.dart';
import 'package:vela/src/now_playing/track_panel.dart';
import 'package:vela/src/shell/queue_panel.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

import 'fakes.dart';

// Kitalált mintaadatok (a tervek szerint).
const a = r'E:\Zenetár\Lidia Mare\2021 - Fekete tenger\01 Partvonal.dsf';
const b = r'E:\Zenetár\Lidia Mare\2021 - Fekete tenger\02 Só és szél.dsf';
const c = r'E:\Zenetár\Kovács Trió\2019 - Csendes órák\03 Hajnal.flac';

late List<FakeEngine> engines;
late ProviderContainer container;

/// A legutóbb megnyitott álmotor.
FakeEngine get engine => engines.last;

void main() {
  /// [animations]: a lemez forog (ilyenkor nem lehet `pumpAndSettle`).
  Future<void> start(WidgetTester tester, {bool animations = false}) async {
    tester.view.physicalSize = const Size(1440, 1100);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    engines = [];
    container = ProviderContainer(overrides: [
      outputSettingsProvider.overrideWith(MemorySettings.new),
      automixSettingsProvider.overrideWith(MemoryAutomix.new),
      sessionProvider.overrideWith(() => FixedSession(const LoggedOut())),
      connectionProvider.overrideWith(QuietMonitor.new),
      mediaLibraryProvider.overrideWithValue(FakeLibrary({
        a: meta(a, title: 'Partvonal', artist: 'Lidia Mare', album: 'Fekete tenger', format: dsd128),
        b: meta(b, title: 'Só és szél', artist: 'Lidia Mare', album: 'Fekete tenger', format: dsd128),
        c: meta(c, title: 'Hajnal', artist: 'Kovács Trió', format: flac2496),
      })),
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
        builder: (context, child) => MediaQuery(data: MediaQuery.of(context).copyWith(disableAnimations: !animations), child: child!),
        home: const Row(children: [Expanded(child: NowPlayingPage()), SizedBox(width: 400, child: QueuePanel())]),
      ),
    ));
    await tester.pump();
  }

  Future<void> openAndStart(WidgetTester tester, {bool settle = true}) async {
    await container.read(playerProvider.notifier).openPaths([r'E:\Zenetár']);
    engine.emit(const DeviceOpened(
      device: 'Hangszórók (FiiO BTR17)',
      output: OutputFormat(rate: 352800, channels: 2, containerBits: 32, validBits: 24, dop: true, nativeDsd: false, shared: false),
    ));
    engine.emit(const TrackStarted(
      index: 0,
      path: a,
      source: dsd128,
      output: OutputFormat(rate: 352800, channels: 2, containerBits: 32, validBits: 24, dop: true, nativeDsd: false, shared: false),
      verdict: PathVerdict(bitPerfect: true, chipText: 'Bit-perfect', reasons: []),
    ));
    engine.emit(const StateChanged(PlaybackState.playing));
    engine.emit(const PositionChanged(index: 0, secs: 121.4));
    settle ? await tester.pumpAndSettle() : await tester.pump();
  }

  testWidgets('üres sor: megnyitásra hív', (tester) async {
    await start(tester);
    expect(find.text('Húzz ide egy albumot vagy zenefájlokat'), findsOneWidget);
    expect(find.text('Mappa megnyitása'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('Most szól: cím, címkék, jelút, idő – a terv szerint', (tester) async {
    await start(tester);
    await openAndStart(tester);

    expect(engine.calls, ['load 3 0']);
    expect(find.text('Partvonal'), findsWidgets);
    expect(find.descendant(of: find.byType(TrackPanel), matching: find.text('Lidia Mare · Fekete tenger')), findsOneWidget);
    expect(find.text('Lejátszás innen: Fekete tenger · album'), findsOneWidget);
    expect(find.descendant(of: find.byType(TrackPanel), matching: find.text('DSD128')), findsOneWidget);
    expect(find.text('Bit-perfect'), findsOneWidget);
    expect(find.text('2:01'), findsOneWidget);
    expect(find.text('6:07'), findsWidgets);
    expect(find.byTooltip('Szünet'), findsOneWidget);

    // A jelút a bit-perfect jelre nyílik.
    await tester.tap(find.text('Bit-perfect'));
    await tester.pumpAndSettle();
    expect(find.text('DSF · DSD128 · 5,6448 MHz · 1 bit'), findsOneWidget);
    expect(find.text('DoP · 24 bit / 352,8 kHz konténer'), findsOneWidget);
    expect(find.text('FiiO BTR17 · kizárólagos mód · hangerő a DAC-on'), findsOneWidget);
    expect(find.text('FiiO BTR17 · kizárólagos mód'), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pumpAndSettle();
    expect(find.text('DoP · 24 bit / 352,8 kHz konténer'), findsNothing);
    expect(tester.takeException(), isNull);
  });

  testWidgets('a lemez lejátszás közben forog, szünetben áll', (tester) async {
    await start(tester, animations: true);
    await openAndStart(tester, settle: false);
    RotationTransition disc() => tester.widget<RotationTransition>(find.descendant(of: find.byType(Record), matching: find.byType(RotationTransition)));
    // A lemez a kicsúszás (1,5 mp) után kezd forogni, ahogy a tervben.
    await tester.pump(const Duration(milliseconds: 1600));
    await tester.pump(const Duration(milliseconds: 200));
    final t1 = disc().turns.value;
    await tester.pump(const Duration(milliseconds: 500));
    expect(disc().turns.value, isNot(t1));
    engine.emit(const StateChanged(PlaybackState.paused));
    await tester.pump();
    final t2 = disc().turns.value;
    await tester.pump(const Duration(milliseconds: 500));
    expect(disc().turns.value, t2);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('tekerés: csak a pozíció változik, a szám nem', (tester) async {
    await start(tester);
    await openAndStart(tester);
    engine.emit(const Seeked(index: 0, secs: 30));
    await tester.pumpAndSettle();
    expect(find.text('0:30'), findsOneWidget);
    expect(find.text('Bit-perfect'), findsOneWidget);
  });

  testWidgets('vezérlők és sor', (tester) async {
    await start(tester);
    await openAndStart(tester);
    await tester.tap(find.byType(VelaPlayButton));
    await tester.tap(find.byTooltip('Következő'));
    await tester.tap(find.byTooltip('Előző'));
    final hajnal = find.descendant(of: find.byType(QueuePanel), matching: find.text('Hajnal'));
    await tester.tap(hajnal);
    await tester.pump(kDoubleTapMinTime);
    await tester.tap(hajnal);
    await tester.pump();
    expect(find.byTooltip('Töltés…'), findsWidgets, reason: 'ugrás után tölt, amíg meg nem szólal');
    engine.emit(const PositionChanged(index: 0, secs: 122));
    await tester.pumpAndSettle();
    expect(find.byTooltip('Töltés…'), findsNothing);
    expect(engine.calls.skip(1), ['togglePause', 'next', 'previous', 'jump 2']);
  });

  testWidgets('sor: eltávolítás Del-lel és visszavonás, keverés és vissza, ürítés', (tester) async {
    await start(tester);
    await openAndStart(tester);
    final player = container.read(playerProvider.notifier);
    String names() => [for (final q in container.read(playerProvider).queue) q.location.split(r'\').last].join(', ');
    expect(find.text('KÖVETKEZIK · 2 szám'), findsOneWidget);

    // Kijelölés kattintással, Del: kikerül, a lejátszás nem szakad meg.
    await tester.tap(find.descendant(of: find.byType(QueuePanel), matching: find.text('Só és szél')));
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.delete);
    await tester.pumpAndSettle();
    expect(engine.calls.last, 'setUpcoming 0 1');
    expect(engine.upcoming, [c]);
    expect(names(), '01 Partvonal.dsf, 03 Hajnal.flac');
    final toast = container.read(toastProvider)!;
    expect(toast.text, 'Eltávolítva a sorból');
    toast.action!();
    await tester.pumpAndSettle();
    expect(engine.upcoming, [b, c]);

    // Véletlen: a következők keverednek; Sorrendben: visszaáll az eredeti sorrend.
    await tester.tap(find.text('Véletlen'));
    await tester.pumpAndSettle();
    expect(container.read(playerProvider).shuffle, isTrue);
    expect(engine.upcoming.toSet(), {b, c});
    player.moveUpcoming(1, 0);
    await tester.tap(find.text('Sorrendben'));
    await tester.pumpAndSettle();
    expect(engine.upcoming, [b, c]);

    // Áthelyezés, majd ürítés visszavonással.
    player.moveUpcoming(1, 0);
    expect(engine.upcoming, [c, b]);
    await tester.tap(find.byTooltip('A sor ürítése'));
    await tester.pumpAndSettle();
    expect(engine.upcoming, isEmpty);
    expect(find.text('KÖVETKEZIK'), findsOneWidget);
    container.read(toastProvider)!.action!();
    await tester.pumpAndSettle();
    expect(engine.upcoming, [c, b]);
    expect(tester.takeException(), isNull);
  });

  testWidgets('hibás szám: üzenet', (tester) async {
    await start(tester);
    await openAndStart(tester);
    engine.emit(const TrackFailed(index: 1, path: b, message: 'Hibás fájl'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.text('Nem játszható: 02 Só és szél.dsf – Hibás fájl'), findsOneWidget);
  });

  testWidgets('kimenetválasztó: a felismert DAC arany kártyán, a többi a fajtájával', (tester) async {
    await start(tester);
    await openAndStart(tester);
    await tester.tap(find.byTooltip('Kimeneti eszköz és szünet'));
    await tester.pumpAndSettle();
    expect(find.descendant(of: find.byType(InkWell), matching: find.text('FiiO BTR17')), findsOneWidget);
    expect(find.text('USB DAC'), findsOneWidget);
    expect(find.text('768 kHz · 32 bit'), findsOneWidget);
    expect(find.text('DSD'), findsWidgets);
    expect(find.text('192 kHz-ig · alapértelmezett'), findsOneWidget, reason: 'a beépített hangszóró a csúcsával');
    await tester.tap(find.text('USB DAC'));
    await tester.pumpAndSettle();
    expect(container.read(outputSettingsProvider).deviceId, 'btr');
  });

  testWidgets('másik DAC: a régi lejátszó elenged, az új ugyanonnan folytatja', (tester) async {
    await start(tester);
    await openAndStart(tester);
    final old = engine;
    await container.read(outputSettingsProvider.notifier).setDevice('btr');
    await tester.pump();
    expect(old.disposed, isTrue);
    expect(engines, hasLength(2));
    expect(engine.deviceId, 'btr');
    expect(engine.calls, ['load 3 0', 'seek 121']);
  });

  testWidgets('ASIO: natív DSD a jelúton; a DSD módjának váltása csak ASIO-n nyit újra', (tester) async {
    await start(tester);
    final settings = container.read(outputSettingsProvider.notifier);
    await settings.setDevice('asio:FiiO ASIO Driver');
    await tester.pump();
    expect(engines, hasLength(2));
    expect((engine.deviceId, engine.nativeDsd), ('asio:FiiO ASIO Driver', true));

    await container.read(playerProvider.notifier).openPaths([r'E:\Zenetár']);
    const native = OutputFormat(rate: 705600, channels: 2, containerBits: 8, validBits: 8, dop: false, nativeDsd: true, shared: false);
    engine.emit(const DeviceOpened(device: 'FiiO ASIO Driver', output: native));
    engine.emit(const TrackStarted(
      index: 0,
      path: a,
      source: dsd128,
      output: native,
      verdict: PathVerdict(bitPerfect: true, chipText: 'Bit-perfect', reasons: []),
    ));
    engine.emit(const StateChanged(PlaybackState.playing));
    engine.emit(const PositionChanged(index: 0, secs: 0.5));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Bit-perfect'));
    await tester.pumpAndSettle();
    expect(find.text('Natív DSD · DSD128 · 5,6448 MHz'), findsOneWidget);
    expect(find.text('FiiO ASIO Driver · ASIO · hangerő a DAC-on'), findsOneWidget);
    expect(find.text('FiiO ASIO Driver · ASIO'), findsOneWidget);
    expect(find.text('ASIO-meghajtó'), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pumpAndSettle();

    await settings.setNativeDsd(false);
    await tester.pump();
    expect(engines, hasLength(3), reason: 'DoP-ra váltás: új kimenet');
    expect((engine.deviceId, engine.nativeDsd), ('asio:FiiO ASIO Driver', false));
    expect(engine.calls, ['load 3 0'], reason: 'ugyanonnan folytatja');

    await settings.setDevice('btr');
    await tester.pump();
    await settings.setNativeDsd(true);
    await tester.pump();
    expect(engines, hasLength(4), reason: 'WASAPI-n a DSD mindig DoP: nincs újranyitás');
    expect(tester.takeException(), isNull);
  });

  testWidgets('tartási idő: a futó lejátszó azonnal megkapja', (tester) async {
    await start(tester);
    await container.read(outputSettingsProvider.notifier).setHold(const HoldPolicy.forever());
    expect(engine.holdPolicy, const HoldPolicy.forever());
    expect(engines, hasLength(1));
  });
}
