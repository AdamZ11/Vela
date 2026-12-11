import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:vela_api/vela_api.dart';

import 'session.dart';

/// A szerverkapcsolat állapota (az oldalsáv kártyája és a hibasáv).
@immutable
final class ConnectionStatus {
  const ConnectionStatus({this.online = true, this.since, this.nextRetry});

  final bool online;

  /// Mióta nincs kapcsolat.
  final DateTime? since;
  final DateTime? nextRetry;

  /// 10 mp után a tartalom fölött is megjelenik a hibasáv.
  bool bannerAt(DateTime now) => !online && since != null && now.difference(since!) >= const Duration(seconds: 10);
}

final connectionProvider = NotifierProvider<ConnectionMonitor, ConnectionStatus>(ConnectionMonitor.new);

/// Nő, valahányszor a szerver újra elérhető lett: a zenetár adatai ezt figyelik, és
/// újratöltődnek.
final libraryEpochProvider = NotifierProvider<LibraryEpoch, int>(LibraryEpoch.new);

class LibraryEpoch extends Notifier<int> {
  @override
  int build() => 0;
  void bump() => state++;
}

/// Figyeli a szervert: kapcsolat közben 30 mp-enként, kiesés után 5 mp-enként próbálkozik.
/// Visszatéréskor frissíti a munkamenetet és az oldalakat.
class ConnectionMonitor extends Notifier<ConnectionStatus> {
  static const retryEvery = Duration(seconds: 5);
  static const checkEvery = Duration(seconds: 30);
  Timer? _timer;

  @override
  ConnectionStatus build() {
    ref.onDispose(() => _timer?.cancel());
    final session = ref.watch(sessionProvider).value;
    if (session is! LoggedIn) return const ConnectionStatus();
    if (session.offline) {
      _schedule(retryEvery);
      return ConnectionStatus(online: false, since: DateTime.now(), nextRetry: DateTime.now().add(retryEvery));
    }
    _schedule(checkEvery);
    return const ConnectionStatus();
  }

  void _schedule(Duration d) {
    _timer?.cancel();
    _timer = Timer(d, check);
  }

  /// Egy kérés hálózati hibát kapott.
  void reportFailure(Object error) {
    if (error is ApiException && error.isUnauthorized) {
      unawaited(ref.read(sessionProvider.notifier).unauthorized());
      return;
    }
    if (error is! ApiException || !error.isNetwork || !state.online) return;
    state = ConnectionStatus(online: false, since: DateTime.now(), nextRetry: DateTime.now().add(retryEvery));
    _schedule(retryEvery);
  }

  /// Most azonnal (a „Most” gomb, vagy az időzítő).
  Future<void> check() async {
    final session = ref.read(sessionProvider).value;
    if (session is! LoggedIn) return;
    try {
      await session.client.health();
      final wasOffline = !state.online || session.offline;
      state = const ConnectionStatus();
      _schedule(checkEvery);
      if (wasOffline) {
        await ref.read(sessionProvider.notifier).refresh();
        ref.read(libraryEpochProvider.notifier).bump();
      }
    } catch (_) {
      state = ConnectionStatus(online: false, since: state.since ?? DateTime.now(), nextRetry: DateTime.now().add(retryEvery));
      _schedule(retryEvery);
    }
  }
}
