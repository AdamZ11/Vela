import 'dart:async';
import 'dart:io' show Platform;

import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:vela_api/vela_api.dart' as api;
import 'package:vela_engine/vela_engine.dart' show PlaybackState;

import 'player_controller.dart';
import 'session.dart';
import 'settings.dart';

/// A Connect kapcsolata a szerverrel.
enum ConnectStatus {
  /// Nincs kapcsolat (nincs bejelentkezve, offline, vagy épp újrakapcsolódik).
  offline,

  /// Az admin kikapcsolta a szerveren, vagy a szerver még nem tudja.
  disabled,
  online,
}

/// Egy sikertelen kapcsolódás az eszközválasztóban (a sor megrázkódik).
@immutable
final class ConnectFailureView {
  const ConnectFailureView(this.serial, this.device, this.message);
  final int serial;
  final int device;
  final String message;
}

/// A Connect állapota: a felhasználó eszközei, hol szól a zene, mit vezérel ez az app.
@immutable
final class ConnectState {
  const ConnectState({
    this.status = ConnectStatus.offline,
    this.self,
    this.devices = const [],
    this.active,
    this.target,
    this.pending,
    this.failure,
  });

  final ConnectStatus status;

  /// Ennek az appnak az azonosítója (a munkamenete).
  final int? self;

  /// A felhasználó eszközei (ez az app is köztük), a csatlakozottak élő állapotával.
  final List<api.ConnectDevice> devices;

  /// A legutóbb lejátszást kezdő eszköz.
  final int? active;

  /// A vezérelt másik eszköz (távoli mód); `null`: ez az eszköz.
  final int? target;

  /// Az eszköz, amelyre most adja át a lejátszást (a kapcsolódás animációjához).
  final int? pending;
  final ConnectFailureView? failure;

  bool get online => status == ConnectStatus.online;

  api.ConnectDevice? device(int? id) {
    if (id == null) return null;
    for (final d in devices) {
      if (d.id == id) return d;
    }
    return null;
  }

  /// A többi eszköz száma a hálózaton (ez nélkül), ami csatlakozva van.
  int get othersOnline => devices.where((d) => d.online && d.id != self).length;

  ConnectState copyWith({
    ConnectStatus? status,
    int? Function()? self,
    List<api.ConnectDevice>? devices,
    int? Function()? active,
    int? Function()? target,
    int? Function()? pending,
    ConnectFailureView? Function()? failure,
  }) =>
      ConnectState(
        status: status ?? this.status,
        self: self != null ? self() : this.self,
        devices: devices ?? this.devices,
        active: active != null ? active() : this.active,
        target: target != null ? target() : this.target,
        pending: pending != null ? pending() : this.pending,
        failure: failure != null ? failure() : this.failure,
      );
}

/// Melyik platformként mutatkozik be az app (a tesztben felülírható).
final connectPlatformProvider = Provider<api.DevicePlatform>((ref) => Platform.isAndroid ? api.DevicePlatform.android : api.DevicePlatform.windows);

/// A Connect-kapcsolat megnyitása (a tesztben hamis csatorna).
final connectChannelProvider = Provider<Future<api.ConnectChannel> Function(LoggedIn session)>(
  (ref) => (session) => session.client.openConnect(userAgent: 'Vela/0.1.0 ( https://github.com/AdamZ11/Vela )'),
);

final connectProvider = NotifierProvider<ConnectController, ConnectState>(ConnectController.new);

/// Vela Connect: kapcsolat a szerverrel, a saját lejátszás jelentése, a távoli eszközök
/// vezérlése és az átadás.
class ConnectController extends Notifier<ConnectState> implements RemoteControl {
  api.ConnectChannel? _channel;
  StreamSubscription<api.ConnectMessage>? _sub;
  Timer? _retry;
  Timer? _heartbeat;
  Timer? _pendingTimeout;
  var _backoff = const Duration(seconds: 2);
  var _connecting = false;
  var _disposed = false;
  var _failures = 0;

  /// A többi eszköz sora és állapota (mikor jött).
  final _queues = <int, (int, List<api.RemoteQueueItem>)>{};
  final _states = <int, (api.RemotePlayerState, DateTime)>{};

  /// A saját lejátszás utoljára jelentett sora és állapota.
  var _revision = 0;
  List<String>? _sentQueue;
  api.RemotePlayerState? _sentState;
  DateTime? _sentAt;
  String? _sentOutput;

  @override
  ConnectState build() {
    ref.onDispose(_shutdown);
    ref.listen(sessionProvider, (_, next) => _onSession(next.value));
    ref.listen(playerProvider, (_, next) => _report(next));
    try {
      ref.listen(automixSettingsProvider, (_, _) => _report(ref.read(playerProvider)));
    } catch (_) {
      // Beállítások nélkül (tesztben) nincs Automix.
    }
    ref.read(playerProvider.notifier).attachRemote(this);
    scheduleMicrotask(() => _onSession(ref.read(sessionProvider).value));
    return const ConnectState();
  }

  PlayerController get _player => ref.read(playerProvider.notifier);

  // ---- Kapcsolat ----

  void _onSession(SessionState? session) {
    if (_disposed) return;
    if (session is LoggedIn && !session.offline) {
      if (_channel == null && !_connecting) unawaited(_connect());
    } else {
      _disconnect();
      state = const ConnectState();
    }
  }

  /// A kapcsolódás közben kijelentkezett, offline lett vagy másik fiókra váltott-e.
  bool _stale(LoggedIn session) {
    if (_disposed) return true;
    final now = ref.read(sessionProvider).value;
    return now is! LoggedIn || now.offline || now.token != session.token;
  }

  Future<void> _connect() async {
    final session = ref.read(sessionProvider).value;
    if (session is! LoggedIn || session.offline || _disposed) return;
    _connecting = true;
    _retry?.cancel();
    var stale = false;
    try {
      final info = await session.client.connectDevices();
      if (_stale(session)) {
        stale = true;
        return;
      }
      if (!info.enabled) {
        state = state.copyWith(status: ConnectStatus.disabled, devices: const [], target: () => null);
        _schedule(const Duration(minutes: 5));
        return;
      }
      final channel = await ref.read(connectChannelProvider)(session);
      if (_stale(session)) {
        stale = true;
        unawaited(channel.close().catchError((_) {}));
        return;
      }
      _channel = channel;
      _sub = channel.messages.listen(_onMessage, onDone: _onClosed, onError: (_) => _onClosed());
      _backoff = const Duration(seconds: 2);
      _failures = 0;
    } on api.ApiException catch (e) {
      if (_stale(session)) {
        stale = true;
        return;
      }
      if (e.status == 404) {
        // Régebbi szerver: nincs Connect.
        state = state.copyWith(status: ConnectStatus.disabled);
        return;
      }
      _onFailed();
    } catch (_) {
      if (_stale(session)) {
        stale = true;
      } else {
        _onFailed();
      }
    } finally {
      _connecting = false;
      // Közben másik fiókkal lépett be: annak a munkamenetével újra.
      if (stale && !_disposed) _onSession(ref.read(sessionProvider).value);
    }
  }

  void _onFailed() {
    _failures++;
    state = state.copyWith(status: ConnectStatus.offline);
    _schedule(_backoff);
    final next = _backoff * 2;
    _backoff = next > const Duration(seconds: 30) ? const Duration(seconds: 30) : next;
  }

  void _schedule(Duration after) {
    _retry?.cancel();
    _retry = Timer(after, () {
      if (_channel == null && !_connecting) unawaited(_connect());
    });
  }

  void _onClosed() {
    if (_disposed) return;
    _closeChannel();
    _queues.clear();
    _states.clear();
    final wasRemote = state.target != null;
    state = state.copyWith(status: ConnectStatus.offline, target: () => null, pending: () => null);
    if (wasRemote) _player.showRemote(null);
    final session = ref.read(sessionProvider).value;
    if (session is LoggedIn && !session.offline) _onFailed();
  }

  void _closeChannel() {
    _heartbeat?.cancel();
    _heartbeat = null;
    unawaited(_sub?.cancel());
    _sub = null;
    final c = _channel;
    _channel = null;
    if (c != null) unawaited(c.close().catchError((_) {}));
    _sentQueue = null;
    _sentState = null;
    _sentOutput = null;
  }

  void _disconnect() {
    _retry?.cancel();
    _pendingTimeout?.cancel();
    final wasRemote = state.target != null;
    _closeChannel();
    _queues.clear();
    _states.clear();
    if (wasRemote) _player.showRemote(null);
  }

  /// A provider megszűnésekor: itt már sem az állapothoz, sem más providerhez nem nyúlhat.
  void _shutdown() {
    _disposed = true;
    _retry?.cancel();
    _pendingTimeout?.cancel();
    _closeChannel();
  }

  bool _send(Map<String, Object?> message) => _channel?.send(message) ?? false;

  // ---- Üzenetek ----

  void _onMessage(api.ConnectMessage m) {
    switch (m) {
      case api.ConnectWelcome():
        state = state.copyWith(status: ConnectStatus.online, self: () => m.device, devices: m.devices, active: () => m.active);
        _hello(force: true);
        _report(ref.read(playerProvider), force: true);
        _heartbeat = Timer.periodic(const Duration(seconds: 5), (_) => _report(ref.read(playerProvider)));
        _reconcile();
      case api.ConnectDevicesChanged():
        final pending = state.pending;
        state = state.copyWith(devices: _withLive(m.devices), active: () => m.active);
        if (pending != null && pending != state.self && m.active == pending) {
          // Átadás két másik eszköz között: az átvevő lett a most szóló.
          _settle(pending);
        }
        _reconcile();
      case api.RemoteStateChanged():
        _states[m.device] = (m.state, DateTime.now());
        state = state.copyWith(devices: _withLive(state.devices));
        if (m.device == state.target) _mirror();
        _reconcile();
      case api.RemoteQueueChanged():
        _queues[m.device] = (m.revision, m.items);
        state = state.copyWith(devices: _withLive(state.devices));
        if (m.device == state.target) _mirror();
      case api.RemoteCommandReceived():
        _player.applyRemoteCommand(m.command, m.tracks);
      case api.TakeoverReceived():
        _pendingTimeout?.cancel();
        state = state.copyWith(target: () => null, pending: () => null);
        _player.takeOver(m);
        _player.announce('Most ezen az eszközön szól.');
      case api.ReleasedReceived():
        // Átadtuk: itt megáll, ez az app az átvevőt vezérli tovább.
        _player.stop();
        _settle(m.to);
      case api.ConnectFailure():
        final pending = state.pending;
        if (pending != null) {
          _fail(pending, m.code == 'local_track' ? m.message : 'Nem érhető el');
        } else if (m.code != 'bad_message') {
          _player.announce(m.message);
        }
    }
  }

  /// A lista az élő állapotokkal és a szóló számmal (a sorból).
  List<api.ConnectDevice> _withLive(List<api.ConnectDevice> devices) => [
        for (final d in devices)
          if (!d.online || d.id == state.self)
            d
          else
            api.ConnectDevice(
              id: d.id,
              name: d.name,
              platform: d.platform,
              output: d.output,
              online: d.online,
              lastSeenAt: d.lastSeenAt,
              state: _states[d.id]?.$1 ?? d.state,
              track: _currentTrack(d.id) ?? d.track,
            ),
      ];

  api.Track? _currentTrack(int device) {
    final q = _queues[device];
    final st = _states[device]?.$1;
    if (q == null || st == null || st.revision != q.$1) return null;
    final i = st.index;
    return i != null && i >= 0 && i < q.$2.length ? q.$2[i].track : null;
  }

  /// A vezérelt eszköz sora és állapota a lejátszónak.
  void _mirror() {
    final id = state.target;
    final device = state.device(id);
    if (id == null || device == null) return;
    final q = _queues[id];
    final st = _states[id];
    _player.showRemote(RemoteMirror(
      device: device,
      queue: q?.$2 ?? const [],
      revision: q?.$1 ?? -1,
      state: st?.$1,
      receivedAt: st?.$2 ?? DateTime.now(),
    ));
  }

  /// Ha a vezérelt eszköz eltűnt, vissza a helyihez; ha itt nem szól semmi, de máshol igen,
  /// azt mutatja (távirányító mód).
  void _reconcile() {
    final target = state.target;
    if (target != null) {
      final d = state.device(target);
      if (d == null || !d.online) {
        state = state.copyWith(target: () => null);
        _player.showRemote(null);
      }
      return;
    }
    final active = state.active;
    if (active == null || active == state.self || state.pending != null) return;
    final d = state.device(active);
    if (d == null || !d.online || !_queues.containsKey(active) || !_localIdle()) return;
    state = state.copyWith(target: () => active);
    _mirror();
  }

  /// Itt nem szól semmi (üres sor, vagy leállt / véget ért).
  bool _localIdle() {
    final p = ref.read(playerProvider);
    if (p.remote != null) return false;
    return !p.hasQueue || p.state == PlaybackState.stopped || p.state == PlaybackState.ended;
  }

  // ---- A saját lejátszás jelentése ----

  void _hello({bool force = false}) {
    final output = ref.read(playerProvider).device;
    if (!force && output == _sentOutput) return;
    _sentOutput = output;
    _send({'type': 'hello', 'platform': ref.read(connectPlatformProvider).name, 'output': output});
  }

  void _report(PlayerViewState p, {bool force = false}) {
    if (_channel == null || state.status != ConnectStatus.online) return;
    if (p.device != _sentOutput && p.device != null) _hello();
    // Távoli módban a lejátszó a másik eszközt mutatja: azt nem jelentjük.
    if (p.remote != null) return;
    final locations = [for (final q in p.queue) q.location];
    if (force || !listEquals(locations, _sentQueue)) {
      _revision++;
      _sentQueue = locations;
      _send({
        'type': 'queue',
        'revision': _revision,
        'items': [
          for (final q in p.queue) q.libraryTrackId != null ? {'id': q.libraryTrackId} : {'name': q.track?.title ?? q.location.split(RegExp(r'[\\/]')).last},
        ],
      });
      force = true;
    }
    if (_sentQueue!.isEmpty && !force) return;
    AutomixSettings automix;
    try {
      automix = ref.read(automixSettingsProvider);
    } catch (_) {
      automix = const AutomixSettings();
    }
    final current = p.current;
    final verdict = p.verdict?.chipText;
    final format = [?current?.track?.format, ?verdict].where((s) => s.isNotEmpty).join(' · ');
    final next = api.RemotePlayerState(
      revision: _revision,
      index: p.index,
      position: p.position,
      playing: p.playing,
      shuffle: p.shuffle,
      automix: automix.on,
      automixLength: automix.length.toDouble(),
      format: format.isEmpty ? null : format,
    );
    final prev = _sentState;
    final now = DateTime.now();
    if (!force && prev != null) {
      final same = prev.revision == next.revision &&
          prev.index == next.index &&
          prev.playing == next.playing &&
          prev.shuffle == next.shuffle &&
          prev.automix == next.automix &&
          prev.automixLength == next.automixLength &&
          prev.format == next.format;
      // A pozíció a többi eszközön magától halad; csak ugrásnál és ötmásodpercenként megy.
      final expected = prev.position + (prev.playing ? now.difference(_sentAt!) : Duration.zero);
      final drift = (next.position - expected).abs();
      final stale = next.playing && now.difference(_sentAt!) >= const Duration(seconds: 5);
      if (same && drift < const Duration(milliseconds: 1500) && !stale) return;
    }
    _sentState = next;
    _sentAt = now;
    _send({'type': 'state', ...next.toJson()});
  }

  // ---- Vezérlés ----

  /// Távoli módban a lejátszó parancsai a vezérelt eszközre.
  @override
  void send(api.ConnectCommand command) {
    final target = state.target;
    if (target == null) return;
    if (!_send({'type': 'command', 'target': target, 'command': command.toJson()})) {
      // A kapcsolat épp megszakadt: a parancs nem ment át, ezt jelezzük.
      _player.announce('${state.device(target)?.name ?? 'Az eszköz'} nem érhető el.');
    }
  }

  @override
  void goLocal() {
    if (state.target == null) return;
    state = state.copyWith(target: () => null);
    _player.showRemote(null);
  }

  /// Az eszközválasztó: a lejátszás erre az eszközre kerül (ugyanonnan folytatódik), vagy
  /// ha itt nem szólt semmi, ezt az eszközt vezérli ez az app.
  void select(int id) {
    final s = state;
    final d = s.device(id);
    if (!s.online || d == null || !d.online) {
      _fail(id, 'Nem érhető el');
      return;
    }
    final self = s.self;
    final local = ref.read(playerProvider);
    // Ahol most a lejátszás van: a vezérelt eszköz, vagy ez, ha itt van sor.
    final source = s.target ?? (local.remote == null && !_localIdle() ? self : null);
    if (id == self) {
      if (s.target == null) return;
      if (!_queues.containsKey(s.target)) {
        goLocal();
        return;
      }
      _transfer(from: s.target!, to: id);
      return;
    }
    if (source == null || source == id) {
      state = state.copyWith(target: () => id, failure: () => null);
      _mirror();
      _player.announce('Távirányító: ${d.name}');
      return;
    }
    _transfer(from: source, to: id);
  }

  void _transfer({required int from, required int to}) {
    _pendingTimeout?.cancel();
    state = state.copyWith(pending: () => to, failure: () => null);
    _send({'type': 'transfer', 'from': from, 'to': to});
    _pendingTimeout = Timer(const Duration(seconds: 6), () {
      if (state.pending == to) _fail(to, 'Nem érhető el');
    });
  }

  /// Sikeres átadás egy másik eszközre: azt vezérli tovább.
  void _settle(int to) {
    _pendingTimeout?.cancel();
    final d = state.device(to);
    state = state.copyWith(target: () => to, pending: () => null);
    _mirror();
    if (d != null) _player.announce('Most itt szól: ${d.name}');
  }

  void _fail(int device, String message) {
    _pendingTimeout?.cancel();
    final serial = (state.failure?.serial ?? 0) + 1;
    state = state.copyWith(pending: () => null, failure: () => ConnectFailureView(serial, device, message));
  }

  /// A hibás eszköz jelzésének törlése (a választó bezárásakor).
  void clearFailure() {
    if (state.failure != null) state = state.copyWith(failure: () => null);
  }

  /// Hány sikertelen kapcsolódás volt sorban (a felület „újrakapcsolódás” jelzéséhez).
  int get failures => _failures;
}

// ---- Feliratok ----

/// Az eszköz neve a választóban: ez az app „Ez a gép” vagy „Ez a telefon”.
String connectDeviceName(api.ConnectDevice d, {required int? self}) =>
    d.id == self ? (d.platform == api.DevicePlatform.android ? 'Ez a telefon' : 'Ez a gép') : d.name;

String _platformLabel(api.DevicePlatform? p) => switch (p) {
      api.DevicePlatform.windows => 'Vela Windows',
      api.DevicePlatform.android => 'Vela Android',
      null => 'Vela',
    };

/// Mennyi ideje („2 napja”, „tegnap”, „5 perce”).
String agoLabel(DateTime at, {DateTime? now}) {
  final d = (now ?? DateTime.now()).difference(at);
  if (d.inMinutes < 1) return 'az imént';
  if (d.inMinutes < 60) return '${d.inMinutes} perce';
  if (d.inHours < 24) return '${d.inHours} órája';
  if (d.inHours < 48) return 'tegnap';
  return '${d.inDays} napja';
}

/// Az eszköz alcíme: milyen app, milyen kimenetre szól, mit játszik; offline eszköznél mikor
/// látszott utoljára.
String connectDeviceSubtitle(api.ConnectDevice d, {required int? self, DateTime? now}) {
  if (d.id == self) return [d.name, ?d.output].join(' · ');
  if (!d.online) {
    final seen = d.lastSeenAt;
    return seen == null ? _platformLabel(d.platform) : '${_platformLabel(d.platform)} · utoljára ${agoLabel(seen.toLocal(), now: now)}';
  }
  final format = d.state?.format?.split(' · ').first;
  return [_platformLabel(d.platform), ?d.output, if (format != null && format.isNotEmpty) format].join(' · ');
}

/// A választó fejléce: „Vela Connect · 3 eszköz a hálózaton”.
String connectHeader(ConnectState s) {
  final n = s.devices.where((d) => d.online).length;
  return 'Vela Connect · $n eszköz a hálózaton';
}

/// Hol szól a zene: a vezérelt eszköz neve, vagy ennek az eszköznek a neve.
String? playingOnLabel(ConnectState s) {
  if (!s.online) return null;
  final target = s.device(s.target);
  if (target != null) return target.name;
  return s.device(s.self)?.name;
}
