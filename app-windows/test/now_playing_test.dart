import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vela/src/app.dart';
import 'package:vela/src/now_playing/track_panel.dart';
import 'package:vela/src/player_controller.dart';
import 'package:vela/src/settings.dart';
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

import 'fakes.dart';

const a = r'D:\Zene\Yello\A1 Homage To The Mountain.dsf';
const b = r'D:\Zene\Yello\A2 On Track.dsf';
const c = r'D:\Zene\Avenged\11. Exist.flac';

late List<FakeEngine> engines;
late ProviderContainer container;

/// A legutóbb megnyitott álmotor.
FakeEngine get engine => engines.last;

void main() {
  Future<void> start(WidgetTester tester) async {
    tester.view.physicalSize = const Size(1440, 1100);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    engines = [];
    container = ProviderContainer(overrides: [
      outputSettingsProvider.overrideWith(MemorySettings.new),
      mediaLibraryProvider.overrideWithValue(FakeLibrary({
        a: meta(a, title: 'Homage To The Mountain', artist: 'Yello', album: 'Baby', format: dsd128),
        b: meta(b, title: 'On Track', artist: 'Yello', album: 'Baby', format: dsd128),
        c: meta(c, title: 'Exist', artist: 'Avenged Sevenfold', format: flac2496),
      })),
      engineFactoryProvider.overrideWithValue(({deviceId, required hold}) {
        final e = FakeEngine(deviceId: deviceId, hold: hold);
        engines.add(e);
        return e;
      }),
    ]);
    addTearDown(container.dispose);
    await tester.pumpWidget(UncontrolledProviderScope(container: container, child: const VelaApp()));
    await tester.pump();
  }

  Future<void> openAndStart(WidgetTester tester) async {
    await container.read(playerProvider.notifier).openPaths([r'D:\Zene']);
    engine.emit(const DeviceOpened(
      device: 'Hangszórók (FiiO BTR17)',
      output: OutputFormat(rate: 352800, channels: 2, containerBits: 32, validBits: 24, dop: true),
    ));
    engine.emit(const TrackStarted(
      index: 0,
      path: a,
      source: dsd128,
      output: OutputFormat(rate: 352800, channels: 2, containerBits: 32, validBits: 24, dop: true),
      verdict: PathVerdict(bitPerfect: true, chipText: 'Bit-perfect', reasons: []),
    ));
    engine.emit(const StateChanged(PlaybackState.playing));
    engine.emit(const PositionChanged(index: 0, secs: 121.4));
    await tester.pumpAndSettle();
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
    expect(find.text('Homage To The Mountain'), findsWidgets);
    expect(find.text('Yello'), findsOneWidget);
    expect(find.text('Lejátszás innen: Baby · album'), findsOneWidget);
    for (final t in ['DSD128', 'DSF · 5,6448 MHz · 1 bit', '2.0']) {
      final inPanel = find.descendant(of: find.byType(TrackPanel), matching: find.widgetWithText(FormatTag, t));
      expect(inPanel, findsOneWidget, reason: t);
    }
    expect(find.text('Bit-perfect'), findsOneWidget);
    expect(find.text('DSF · DSD128 · 5,6448 MHz · 1 bit'), findsOneWidget);
    expect(find.text('DoP · 24 bit / 352,8 kHz konténer'), findsOneWidget);
    expect(find.text('FiiO BTR17 · kizárólagos mód · hangerő a DAC-on'), findsOneWidget);
    expect(find.text('FiiO BTR17 · kizárólagos mód'), findsOneWidget);
    expect(find.text('2:01'), findsOneWidget);
    expect(find.text('6:07'), findsWidgets);
    expect(find.byTooltip('Szünet'), findsOneWidget);
    expect(tester.takeException(), isNull);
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
    await tester.tap(find.text('Exist'));
    await tester.pump();
    expect(engine.calls.skip(1), ['togglePause', 'next', 'previous', 'jump 2']);
  });

  testWidgets('hibás szám: üzenet', (tester) async {
    await start(tester);
    await openAndStart(tester);
    engine.emit(const TrackFailed(index: 1, path: b, message: 'Hibás fájl'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.text('Nem játszható: A2 On Track.dsf – Hibás fájl'), findsOneWidget);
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

  testWidgets('tartási idő: a futó lejátszó azonnal megkapja', (tester) async {
    await start(tester);
    await container.read(outputSettingsProvider.notifier).setHold(const HoldPolicy.forever());
    expect(engine.holdPolicy, const HoldPolicy.forever());
    expect(engines, hasLength(1));
  });
}
