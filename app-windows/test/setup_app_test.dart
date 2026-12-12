import 'dart:io';

import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vela/src/setup/installer.dart';
import 'package:vela/src/setup/setup_app.dart';
import 'package:vela/src/version.dart';

import 'setup_fakes.dart';

void main() {
  late Directory root;
  late FakeSystem system;
  late Directory source;
  late List<int> exits;

  setUp(() {
    root = Directory.systemTemp.createTempSync('vela-telepito-kepernyo');
    system = FakeSystem(root);
    source = makeSource(root);
    exits = [];
  });
  tearDown(() {
    try {
      root.deleteSync(recursive: true);
    } on FileSystemException {
      // Windows néha még fogja.
    }
  });

  String target() => '${root.path}${sep}Programs${sep}Vela';

  Future<void> start(WidgetTester tester, List<String> args, {({String settings, String cache})? data}) async {
    // A tesztbetűtípus minden betűje négyzet (szélesebb a valódinál): ezért nagyobb a nézet,
    // mint a telepítő 720 × 460-as ablaka.
    tester.view.physicalSize = const Size(1100, 640);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    tester.platformDispatcher.accessibilityFeaturesTestValue = const FakeAccessibilityFeatures(disableAnimations: true);
    addTearDown(tester.platformDispatcher.clearAccessibilityFeaturesTestValue);
    await tester.pumpWidget(SetupApp(
      args: SetupArgs.parse(args)!,
      system: system,
      source: source.path,
      exitApp: exits.add,
      dataDirs: data,
    ));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));
  }

  /// A valódi fájlműveletek a teszt hamis órája mellett nem futnak: ezért futtatjuk őket kézzel,
  /// amíg a [text] meg nem jelenik.
  Future<void> waitFor(WidgetTester tester, String text) async {
    for (var i = 0; i < 100 && find.text(text).evaluate().isEmpty; i++) {
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 30)));
      await tester.pump(const Duration(milliseconds: 50));
    }
    expect(find.text(text), findsOneWidget);
  }

  testWidgets('telepítés végig: üdvözlés → haladás → kész, szerver és kimenet, indítás', (tester) async {
    await start(tester, ['--telepites', '--hely', target()]);
    expect(find.text('Vela telepítése'), findsOneWidget);
    expect(find.text('nem kell'), findsOneWidget);
    expect(find.text(target()), findsOneWidget);
    expect(find.text('A saját zenetárad,\nveszteség nélkül.'), findsOneWidget);

    await tester.tap(find.text('Telepítés'));
    await tester.pump();
    await waitFor(tester, 'Kész, minden a helyén');
    await tester.pump(const Duration(seconds: 1));
    expect(find.text('Nappali szerver'), findsOneWidget);
    expect(find.text('192.168.1.20:8080 · a hálózaton'), findsOneWidget);
    expect(find.text('Hangszórók (FiiO BTR17)'), findsOneWidget);
    expect(File('${target()}${sep}vela.exe').existsSync(), isTrue);
    expect(system.calls, containsAllInOrder(['shortcut programs', 'register']));

    await tester.tap(find.text('Vela indítása'));
    await tester.pump();
    expect(system.calls.last, 'launch vela.exe');
    expect(exits, [0]);
  });

  testWidgets('beállítások: hely és parancsikonok', (tester) async {
    await start(tester, ['--telepites', '--hely', target()]);
    await tester.tap(find.text('Beállítások'));
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.text('Telepítés helye'), findsOneWidget);
    expect(find.text('Start menü'), findsOneWidget);
    await tester.tap(find.text('Asztali parancsikon'));
    await tester.pump();
    await tester.tap(find.text('Vissza'));
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.text('Vela telepítése'), findsOneWidget);

  });

  testWidgets('kevés hely: figyelmeztet, és nem indul a telepítés', (tester) async {
    system.free = 1024;
    await start(tester, ['--telepites', '--hely', target()]);
    expect(find.textContaining('Nincs elég hely ezen a meghajtón'), findsOneWidget);
    await tester.tap(find.text('Telepítés'));
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.text('Vela telepítése'), findsOneWidget);
    expect(Directory(target()).existsSync(), isFalse);
  });

  testWidgets('fut a Vela: bezárás és folytatás', (tester) async {
    system.runningIn = [4242];
    await start(tester, ['--telepites', '--hely', target()]);
    await tester.tap(find.text('Telepítés'));
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.text('A Vela most fut'), findsOneWidget);
    expect(find.textContaining('4242'), findsOneWidget);

    await tester.tap(find.text('Bezárás és folytatás'));
    await tester.pump();
    await waitFor(tester, 'Kész, minden a helyén');
    expect(system.calls.first, 'close 4242');
  });

  testWidgets('fut a Vela, és nem zárul be: hibaüzenet, marad a képernyő', (tester) async {
    system
      ..runningIn = [4242]
      ..closeWorks = false;
    await start(tester, ['--telepites', '--hely', target()]);
    await tester.tap(find.text('Telepítés'));
    await tester.pump(const Duration(milliseconds: 400));
    await tester.tap(find.text('Bezárás és folytatás'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.text('A Vela nem zárult be. Zárd be kézzel, majd próbáld újra.'), findsOneWidget);
    await tester.tap(find.text('Mégse'));
    expect(exits, [0]);
  });

  testWidgets('idegen mappa: hiba kóddal, vissza lehet lépni', (tester) async {
    Directory(target()).createSync(recursive: true);
    File('${target()}${sep}fontos.txt').writeAsStringSync('x');
    await start(tester, ['--telepites', '--hely', target()]);
    await tester.tap(find.text('Telepítés'));
    await tester.pump();
    await waitFor(tester, 'Nem sikerült');
    expect(find.text('Kód: VELA-E-MAPPA'), findsOneWidget);
    await tester.tap(find.text('Vissza'));
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.text('Vela telepítése'), findsOneWidget);
  });

  testWidgets('frissítés: kérdés nélkül fut, aztán indítja az új Velát', (tester) async {
    Directory(target()).createSync(recursive: true);
    File('${target()}$sep$installMarker').writeAsStringSync('{"version":"0.0.9","desktopShortcut":true}');
    await start(tester, ['--frissites', '--var', '77', '--hely', target()]);
    expect(find.text('Frissítés'), findsOneWidget);
    expect(find.text('korábbi: 0.0.9'), findsOneWidget);
    await waitFor(tester, 'Frissítve: $velaVersion');
    await tester.pump(const Duration(seconds: 1));
    expect(system.calls.last, 'launch vela.exe');
    expect(exits, [0]);
    expect(File('${system.folder('desktop')}${sep}Vela.lnk').existsSync(), isTrue);
  });

  testWidgets('eltávolítás: a beállítások maradnak, a gyorsítótár törlődik', (tester) async {
    await tester.runAsync(() => Installer(system).install(source: source.path, target: target(), desktopShortcut: false).drain<void>());
    final settings = Directory('${root.path}${sep}Roaming${sep}Vela')..createSync(recursive: true);
    final cache = Directory('${root.path}${sep}Local${sep}Vela')..createSync(recursive: true);
    File('${cache.path}${sep}borito.jpg').writeAsBytesSync(List.filled(3000, 1));
    system.calls.clear();
    await start(tester, ['--eltavolitas', '--hely', target()], data: (settings: settings.path, cache: cache.path));
    expect(find.text('Vela eltávolítása'), findsOneWidget);
    expect(find.text('A zenéd a szerveren marad.'), findsOneWidget);
    await tester.tap(find.text('Eltávolítás'));
    await tester.pump();
    await waitFor(tester, 'A Vela eltávolítva');
    expect(system.calls, ['unregister', 'deleteAfterExit']);
    expect(cache.existsSync(), isFalse);
    expect(settings.existsSync(), isTrue);
    await tester.tap(find.text('Bezárás'));
    expect(exits, [0]);
  });

  testWidgets('eltávolítás nem telepített mappából: hiba, nem töröl', (tester) async {
    await start(tester, ['--eltavolitas', '--hely', source.path]);
    expect(find.text('Nem sikerült'), findsOneWidget);
    expect(find.text('Kód: VELA-E-NEMTELEPITETT'), findsOneWidget);
    expect(find.text('Újrapróbálás'), findsNothing);
    expect(system.calls, isEmpty);
  });
}
