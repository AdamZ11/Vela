import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:shared_preferences/shared_preferences.dart';
import 'package:shared_preferences_platform_interface/in_memory_shared_preferences_async.dart';
import 'package:shared_preferences_platform_interface/shared_preferences_async_platform_interface.dart';
import 'package:vela/src/server/session.dart';
import 'package:vela/src/server/token_store.dart';
import 'package:vela/src/settings.dart';

import 'fakes.dart';

late MemoryTokenStore store;

Future<ProviderContainer> make(FakeServer server, {Map<String, Object> prefs = const {}, String? token}) async {
  SharedPreferencesAsyncPlatform.instance = InMemorySharedPreferencesAsync.withData({...prefs});
  final p = await SharedPreferencesWithCache.create(cacheOptions: const SharedPreferencesWithCacheOptions());
  store = MemoryTokenStore();
  if (token != null) await store.write(token);
  final c = ProviderContainer(overrides: [
    preferencesProvider.overrideWithValue(p),
    tokenStoreProvider.overrideWithValue(store),
    clientFactoryProvider.overrideWithValue(server.connect),
    deviceNameProvider.overrideWithValue('Nappali PC'),
  ]);
  addTearDown(c.dispose);
  return c;
}

const saved = {
  'server.url': 'http://vela.local:8080',
  'server.name': 'vela-01',
  'server.user': ['1', 'peti', 'Péter', 'listener'],
};

void main() {
  test('első indítás: belépés jön', () async {
    final c = await make(FakeServer({}));
    expect(await c.read(sessionProvider.future), isA<LoggedOut>());
  });

  test('mentett token: ellenőrzi a szerveren, és bejelentkezve indul', () async {
    final server = FakeServer({'/api/me': (_) => {'user': userJson(), 'session': loginJson()['session']}});
    final c = await make(server, prefs: saved, token: 'tok-1');
    final s = await c.read(sessionProvider.future);
    expect(s, isA<LoggedIn>());
    s as LoggedIn;
    expect(s.offline, isFalse);
    expect(s.serverName, 'vela-01');
    expect(s.user.shownName, 'Péter');
    expect(server.requests.single.headers['authorization'], 'Bearer tok-1');
  });

  test('visszavont token: kijelentkezve, üzenettel, a token törlődik', () async {
    final server = FakeServer({
      '/api/me': (_) => jsonResponse({'error': {'code': 'unauthorized', 'message': 'Lépj be.'}}, 401),
    });
    final c = await make(server, prefs: saved, token: 'tok-1');
    final s = await c.read(sessionProvider.future);
    expect(s, isA<LoggedOut>());
    s as LoggedOut;
    expect(s.message, contains('Lépj be újra'));
    expect(s.username, 'peti');
    expect(s.server, serverUrl);
    expect(await store.read(), isNull);
  });

  test('nem elérhető szerver: a mentett adatokkal, „offline” indul', () async {
    final server = FakeServer({'/api/me': (_) => throw http.ClientException('connection refused')});
    final c = await make(server, prefs: saved, token: 'tok-1');
    final s = await c.read(sessionProvider.future);
    expect(s, isA<LoggedIn>());
    expect((s as LoggedIn).offline, isTrue);
    expect(s.user.username, 'peti');
  });

  test('belépés: app-munkamenet, „maradjak bejelentkezve” → a token megmarad', () async {
    final server = FakeServer({'POST /api/auth/login': (_) => loginJson()});
    final c = await make(server);
    await c.read(sessionProvider.future);
    await c.read(sessionProvider.notifier).login(server: serverUrl, serverName: 'vela-01', username: 'peti', password: 'titok', remember: true);
    final s = c.read(sessionProvider).value;
    expect(s, isA<LoggedIn>());
    expect((s as LoggedIn).token, 'tok-1');
    expect(await store.read(), 'tok-1');
    expect(server.requests.single.body, contains('"deviceName":"Nappali PC"'));
    expect(server.requests.single.body, contains('"kind":"app"'));
    final prefs = c.read(preferencesProvider);
    expect(prefs.getString('server.url'), 'http://vela.local:8080');
  });

  test('belépés megjegyzés nélkül: a token csak a memóriában', () async {
    final server = FakeServer({'POST /api/auth/login': (_) => loginJson()});
    final c = await make(server);
    await c.read(sessionProvider.future);
    await c.read(sessionProvider.notifier).login(server: serverUrl, serverName: 'vela-01', username: 'peti', password: 'titok', remember: false);
    expect(c.read(sessionProvider).value, isA<LoggedIn>());
    expect(await store.read(), isNull);
  });

  test('kijelentkezés: a szerveren is, a token törlődik, a felhasználónév marad', () async {
    final server = FakeServer({
      '/api/me': (_) => {'user': userJson(), 'session': loginJson()['session']},
      'POST /api/auth/logout': (_) => null,
    });
    final c = await make(server, prefs: saved, token: 'tok-1');
    await c.read(sessionProvider.future);
    await c.read(sessionProvider.notifier).logout();
    final s = c.read(sessionProvider).value;
    expect(s, isA<LoggedOut>());
    expect((s as LoggedOut).username, 'peti');
    expect(await store.read(), isNull);
    expect(server.requests.map((r) => r.url.path), contains('/api/auth/logout'));
  });

  test('otthoni hálózat vagy távoli elérés', () {
    expect(isHomeNetwork(Uri.parse('http://192.168.1.20:8080')), isTrue);
    expect(isHomeNetwork(Uri.parse('http://10.0.0.5:8080')), isTrue);
    expect(isHomeNetwork(Uri.parse('http://172.20.1.1:8080')), isTrue);
    expect(isHomeNetwork(Uri.parse('http://vela.local:8080')), isTrue);
    expect(isHomeNetwork(Uri.parse('http://vela-01:8080')), isTrue);
    expect(isHomeNetwork(Uri.parse('http://100.101.5.7:8080')), isFalse, reason: 'VPN (CGNAT)');
    expect(isHomeNetwork(Uri.parse('https://zene.example.com')), isFalse);
    expect(isHomeNetwork(Uri.parse('http://[fd00::5]:8080')), isTrue);
  });
}
