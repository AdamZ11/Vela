import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela/src/login/login_page.dart';
import 'package:vela/src/login/pair_page.dart';
import 'package:vela/src/server/session.dart';
import 'package:vela/src/ui/widgets.dart';
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

import 'fakes.dart';

/// A belépés képernyő önmagában; a munkamenet állapota a [container]-ből olvasható.
class _Recorder extends SessionController {
  _Recorder(this.server);
  final FakeServer server;

  @override
  Future<SessionState> build() async => const LoggedOut(server: null, username: null);

  @override
  Future<void> login({required Uri server, required String serverName, required String username, required String password, required bool remember}) async {
    final client = this.server.connect(server);
    final r = await client.login(username, password, deviceName: 'Nappali PC');
    state = AsyncData(LoggedIn(client: client, user: r.user, serverName: serverName));
  }

  @override
  Future<void> paired(client, result, {required String serverName}) async {
    state = AsyncData(LoggedIn(client: client, user: result.user, serverName: serverName));
  }
}

late ProviderContainer container;

Future<void> pumpLogin(WidgetTester tester, FakeServer server, {List<FoundServer> found = const [], LoggedOut state = const LoggedOut()}) async {
  tester.view.physicalSize = const Size(1440, 1000);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  container = ProviderContainer(overrides: [
    sessionProvider.overrideWith(() => _Recorder(server)),
    clientFactoryProvider.overrideWithValue(server.connect),
    serverDiscoveryProvider.overrideWith((ref) async => found),
    deviceNameProvider.overrideWithValue('Nappali PC'),
  ]);
  addTearDown(container.dispose);
  await tester.pumpWidget(UncontrolledProviderScope(
    container: container,
    child: MaterialApp(
      theme: VelaTheme.dark(),
      builder: (context, child) => Stack(children: [child!, Overlay(initialEntries: [OverlayEntry(builder: (_) => const ToastHost())])]),
      home: LoginPage(state: state),
    ),
  ));
  await tester.pump();
  await tester.pump();
}

Finder field(String label) => find.descendant(of: find.widgetWithText(VelaField, label), matching: find.byType(TextField));

void main() {
  const found = [FoundServer(name: 'vela-01', version: '0.1.0', host: '192.168.1.20', port: 8080)];

  testWidgets('a hálózaton talált szerver kiválasztva, „megtalálva” jelzéssel', (tester) async {
    await pumpLogin(tester, FakeServer({}), found: found);
    expect(find.text('vela-01'), findsOneWidget);
    expect(find.text('192.168.1.20:8080'), findsOneWidget);
    expect(find.text('megtalálva'), findsOneWidget);
    expect(find.text('Másik szerver címe…'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('üres mezők: hullámos hiba a mezők alatt, kérés nélkül', (tester) async {
    final server = FakeServer({});
    await pumpLogin(tester, server, found: found);
    await tester.tap(find.text('Belépés'));
    await tester.pump(const Duration(milliseconds: 800));
    expect(find.text('Írd be a felhasználóneved.'), findsOneWidget);
    expect(find.text('Írd be a jelszót.'), findsOneWidget);
    expect(find.byType(FieldErrorWave), findsNWidgets(2));
    expect(server.requests, isEmpty);
  });

  testWidgets('hibás jelszó: a szerver üzenete a jelszó alatt', (tester) async {
    final server = FakeServer({
      'POST /api/auth/login': (_) => jsonResponse({'error': {'code': 'invalid_credentials', 'message': 'Hibás felhasználónév vagy jelszó.'}}, 401),
    });
    await pumpLogin(tester, server, found: found);
    await tester.enterText(field('Felhasználónév'), 'peti');
    await tester.enterText(field('Jelszó'), 'rossz');
    await tester.tap(find.text('Belépés'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 800));
    expect(find.text('Hibás felhasználónév vagy jelszó.'), findsOneWidget);
    expect(server.requests.single.url.toString(), 'http://192.168.1.20:8080/api/auth/login');
    expect(container.read(sessionProvider).value, isA<LoggedOut>());
  });

  testWidgets('sikeres belépés Enterrel', (tester) async {
    final server = FakeServer({'POST /api/auth/login': (_) => loginJson()});
    await pumpLogin(tester, server, found: found);
    await tester.enterText(field('Felhasználónév'), 'peti');
    await tester.enterText(field('Jelszó'), 'titok');
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await tester.pump();
    await tester.pump();
    final s = container.read(sessionProvider).value;
    expect(s, isA<LoggedIn>());
    expect((s as LoggedIn).serverName, 'vela-01');
  });

  testWidgets('másik szerver: a cím ellenőrzése, a szerver nevével lép be', (tester) async {
    final server = FakeServer({
      '/api/health': (_) => {'name': 'Pince', 'version': '0.1.0', 'status': 'ok', 'transcoding': []},
      'POST /api/auth/login': (_) => loginJson(),
    });
    await pumpLogin(tester, server);
    // Nincs talált szerver: rögtön a címmező látszik.
    await tester.enterText(field('A szerver címe'), 'nem cím ://');
    await tester.enterText(field('Felhasználónév'), 'peti');
    await tester.enterText(field('Jelszó'), 'titok');
    await tester.tap(find.text('Belépés'));
    await tester.pump(const Duration(milliseconds: 800));
    expect(find.text('Adj meg egy szervercímet (pl. 192.168.1.20:8080).'), findsOneWidget);

    await tester.enterText(field('A szerver címe'), '10.0.0.7');
    await tester.tap(find.text('Belépés'));
    await tester.pump();
    await tester.pump();
    final s = container.read(sessionProvider).value;
    expect(s, isA<LoggedIn>());
    expect((s as LoggedIn).serverName, 'Pince');
    expect(server.requests.last.url.toString(), 'http://10.0.0.7:8080/api/auth/login');
  });

  testWidgets('visszavont munkamenet után a belépésnél sziget figyelmeztet', (tester) async {
    await pumpLogin(tester, FakeServer({}), state: LoggedOut(server: serverUrl, serverName: 'vela-01', username: 'peti', message: 'A bejelentkezés lejárt.'));
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.text('A bejelentkezés lejárt.'), findsOneWidget);
    expect(find.text('vela-01'), findsOneWidget);
    expect(tester.widget<TextField>(field('Felhasználónév')).controller!.text, 'peti');
  });

  testWidgets('QR-párosítás: kód, várakozás, jóváhagyás → belépés', (tester) async {
    var claims = 0;
    final server = FakeServer({
      'POST /api/pair/requests': (_) => jsonResponse({'code': '482913', 'secret': 's3', 'expiresAt': DateTime.now().add(const Duration(minutes: 2)).toUtc().toIso8601String()}, 201),
      'POST /api/pair/requests/claim': (_) =>
          ++claims < 2 ? jsonResponse({'status': 'pending', 'expiresAt': '2030-01-01T00:00:00Z'}, 202) : jsonResponse(loginJson()),
    });
    await pumpLogin(tester, server, found: found);
    await tester.tap(find.text('Párosítás QR-kóddal a mobilról'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.byType(PairPage), findsOneWidget);
    expect(find.text('482 913'), findsOneWidget);
    expect(find.textContaining('egyszer használható'), findsOneWidget);

    await tester.pump(const Duration(seconds: 2));
    await tester.pump();
    expect(claims, 1);
    expect(container.read(sessionProvider).value, isNot(isA<LoggedIn>()));
    await tester.pump(const Duration(seconds: 2));
    await tester.pump();
    expect(find.text('Jóváhagyva – belépés…'), findsOneWidget);
    await tester.pump(const Duration(seconds: 1));
    await tester.pump(const Duration(milliseconds: 500));
    expect(container.read(sessionProvider).value, isA<LoggedIn>());
    expect(find.byType(PairPage), findsNothing);
  });

  test('a QR-kód tartalma: a szerver és a kód', () {
    expect(pairQrPayload(serverUrl, '482913'), 'vela://pair?code=482913&server=http%3A%2F%2Fvela.local%3A8080');
  });
}
