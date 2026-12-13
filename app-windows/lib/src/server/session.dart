import 'dart:async';
import 'dart:io';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:vela_api/vela_api.dart';

import '../settings.dart';
import 'token_store.dart';

/// Új API-kliens a megadott szerverhez (tesztben helyettesíthető).
typedef ClientFactory = VelaClient Function(Uri baseUrl, {String? token});

final clientFactoryProvider = Provider<ClientFactory>((ref) => (url, {token}) => VelaClient(url, token: token));

/// A token tárolója; a `main` adja meg (Windowson DPAPI).
final tokenStoreProvider = Provider<TokenStore>((ref) => MemoryTokenStore());

/// Ennek a gépnek a neve a szerver eszközlistáiban.
final deviceNameProvider = Provider<String>((ref) {
  final host = Platform.localHostname.trim();
  return host.isEmpty ? 'Windows PC' : host;
});

/// A munkamenet állapota.
sealed class SessionState {
  const SessionState();
}

/// Nincs bejelentkezés: a belépés jön. A legutóbbi szerver és felhasználó előre kitöltve.
final class LoggedOut extends SessionState {
  const LoggedOut({this.server, this.serverName, this.username, this.message});
  final Uri? server;
  final String? serverName;
  final String? username;

  /// Miért jelentkeztünk ki (pl. visszavonták a munkamenetet).
  final String? message;
}

/// Bejelentkezve. Ha indításkor a szerver nem volt elérhető, a [user] a legutóbb mentett,
/// és az [offline] jelzi, hogy még nem ellenőriztük.
final class LoggedIn extends SessionState {
  const LoggedIn({required this.client, required this.user, required this.serverName, this.sessionId, this.offline = false});
  final VelaClient client;
  final User user;
  final String serverName;
  final int? sessionId;
  final bool offline;

  String get token => client.token ?? '';

  LoggedIn copyWith({User? user, bool? offline, String? serverName}) => LoggedIn(
        client: client,
        user: user ?? this.user,
        serverName: serverName ?? this.serverName,
        sessionId: sessionId,
        offline: offline ?? this.offline,
      );
}

final sessionProvider = AsyncNotifierProvider<SessionController, SessionState>(SessionController.new);

/// A bejelentkezett szerver kliense. Csak bejelentkezve olvasható.
final apiProvider = Provider<VelaClient>((ref) {
  final s = ref.watch(sessionProvider).value;
  if (s is LoggedIn) return s.client;
  throw StateError('Nincs bejelentkezés.');
});

class SessionController extends AsyncNotifier<SessionState> {
  static const _serverKey = 'server.url';
  static const _serverNameKey = 'server.name';
  static const _userKey = 'server.user';

  @override
  Future<SessionState> build() async {
    final prefs = ref.read(preferencesProvider);
    final url = Uri.tryParse(prefs.getString(_serverKey) ?? '');
    final name = prefs.getString(_serverNameKey);
    final saved = _savedUser();
    final token = await ref.read(tokenStoreProvider).read();
    if (url == null || !url.hasAuthority) return const LoggedOut();
    if (token == null || saved == null) return LoggedOut(server: url, serverName: name, username: saved?.username);

    final client = ref.read(clientFactoryProvider)(url, token: token);
    try {
      final me = await client.me().timeout(const Duration(seconds: 6));
      _saveUser(me.user);
      return LoggedIn(client: client, user: me.user, serverName: name ?? url.host, sessionId: me.session.id);
    } on ApiException catch (e) {
      if (e.isUnauthorized) {
        await ref.read(tokenStoreProvider).clear();
        return LoggedOut(server: url, serverName: name, username: saved.username, message: 'A bejelentkezés lejárt vagy visszavonták. Lépj be újra.');
      }
      return LoggedIn(client: client, user: saved, serverName: name ?? url.host, offline: true);
    } on TimeoutException {
      return LoggedIn(client: client, user: saved, serverName: name ?? url.host, offline: true);
    }
  }

  /// Belépés jelszóval. Hibánál [ApiException]-t dob (a felület a mező alatt mutatja).
  Future<void> login({required Uri server, required String serverName, required String username, required String password, required bool remember}) async {
    final client = ref.read(clientFactoryProvider)(server);
    final result = await client.login(username, password, deviceName: ref.read(deviceNameProvider));
    await _signedIn(client, result, server: server, serverName: serverName, remember: remember);
  }

  /// Egy másik eszközön jóváhagyott párosítás után.
  Future<void> paired(VelaClient client, LoginResult result, {required String serverName}) =>
      _signedIn(client, result, server: client.baseUrl, serverName: serverName, remember: true);

  Future<void> _signedIn(VelaClient client, LoginResult result, {required Uri server, required String serverName, required bool remember}) async {
    final prefs = ref.read(preferencesProvider);
    await prefs.setString(_serverKey, server.toString());
    await prefs.setString(_serverNameKey, serverName);
    _saveUser(result.user);
    final store = ref.read(tokenStoreProvider);
    if (remember && result.token != null) {
      await store.write(result.token!);
    } else {
      await store.clear();
    }
    state = AsyncData(LoggedIn(client: client, user: result.user, serverName: serverName, sessionId: result.session.id));
  }

  /// A szerver újra elérhető: friss felhasználói adatok, és már nem „offline”.
  Future<void> refresh() async {
    final s = state.value;
    if (s is! LoggedIn) return;
    try {
      final me = await s.client.me();
      _saveUser(me.user);
      state = AsyncData(s.copyWith(user: me.user, offline: false));
    } on ApiException catch (e) {
      if (e.isUnauthorized) await _expired(s);
    }
  }

  /// Egy kérés 401-et kapott: a munkamenetet visszavonták.
  Future<void> unauthorized() async {
    final s = state.value;
    if (s is LoggedIn) await _expired(s);
  }

  Future<void> _expired(LoggedIn s) async {
    await ref.read(tokenStoreProvider).clear();
    state = AsyncData(LoggedOut(
      server: s.client.baseUrl,
      serverName: s.serverName,
      username: s.user.username,
      message: 'A bejelentkezés lejárt vagy visszavonták. Lépj be újra.',
    ));
  }

  /// Kijelentkezés: a szerveren is lezárja a munkamenetet (ha elérhető).
  Future<void> logout({bool otherServer = false}) async {
    final s = state.value;
    if (s is! LoggedIn) return;
    try {
      await s.client.logout().timeout(const Duration(seconds: 4));
    } catch (_) {
      // A szerver nem érhető el: a token itt akkor is törlődik.
    }
    await ref.read(tokenStoreProvider).clear();
    state = AsyncData(LoggedOut(
      server: otherServer ? null : s.client.baseUrl,
      serverName: otherServer ? null : s.serverName,
      username: otherServer ? null : s.user.username,
    ));
  }

  /// A jelszócsere után (ideiglenes jelszó) már nem kell újra cserélni.
  void passwordChanged() {
    final s = state.value;
    if (s is! LoggedIn) return;
    final u = s.user;
    final user = User(id: u.id, username: u.username, displayName: u.displayName, role: u.role, mustChangePassword: false);
    _saveUser(user);
    state = AsyncData(s.copyWith(user: user));
  }

  User? _savedUser() {
    final prefs = ref.read(preferencesProvider);
    final raw = prefs.getStringList(_userKey);
    if (raw == null || raw.length < 4) return null;
    return User(
      id: int.tryParse(raw[0]) ?? 0,
      username: raw[1],
      displayName: raw[2].isEmpty ? null : raw[2],
      role: raw[3] == 'admin' ? Role.admin : Role.listener,
      mustChangePassword: false,
    );
  }

  void _saveUser(User u) {
    unawaited(ref.read(preferencesProvider).setStringList(_userKey, ['${u.id}', u.username, u.displayName ?? '', u.role.name]));
  }
}

/// A szerver címe otthoni hálózat-e (magánhálózati cím vagy `.local` név). VPN-en át
/// (pl. 100.64.0.0/10) és nyilvános címen „távoli”.
bool isHomeNetwork(Uri server) {
  final host = server.host.toLowerCase();
  if (host == 'localhost' || host.endsWith('.local') || host.endsWith('.lan') || host.endsWith('.home.arpa')) return true;
  final ip = InternetAddress.tryParse(host);
  if (ip == null) return !host.contains('.');
  if (ip.isLoopback || ip.isLinkLocal) return true;
  if (ip.type == InternetAddressType.IPv4) {
    final b = ip.rawAddress;
    return b[0] == 10 || (b[0] == 172 && b[1] >= 16 && b[1] < 32) || (b[0] == 192 && b[1] == 168);
  }
  return (ip.rawAddress[0] & 0xfe) == 0xfc;
}
