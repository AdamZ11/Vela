/// Az Android-oldal: eszköznév, rendszerverzió, multicast-zár, a token tárolása és a hálózat
/// típusa (ettől függ a szerverszámok minősége).
library;

import 'package:connectivity_plus/connectivity_plus.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart' show setUsbDirect;

const _system = MethodChannel('hu.vela/system');

/// A telefon neve a szerver eszközlistájában („Google Pixel 8”).
Future<String> androidDeviceName() async {
  try {
    return await _system.invokeMethod<String>('deviceName') ?? 'Android';
  } on Exception {
    return 'Android';
  }
}

/// Az Android API-szintje (34 = Android 14).
Future<int> androidSdkInt() async {
  try {
    return await _system.invokeMethod<int>('sdkInt') ?? 0;
  } on Exception {
    return 0;
  }
}

/// A szerverkereséshez (mDNS) a Wi-Fi multicast-zára; nélküle a rendszer eldobja a csomagokat.
Future<void> setMulticastLock(bool on) async {
  try {
    await _system.invokeMethod<void>('multicast', on);
  } on Exception {
    // Tesztben, vagy ha nincs Wi-Fi: a kézi cím marad.
  }
}

/// Az Android API-szintje (a `main` adja meg).
final sdkIntProvider = Provider<int>((ref) => 34);

/// A saját USB-meghajtó (alapból be): az USB DAC-ot a Vela közvetlenül hajtja meg, minden
/// telefonon bit-perfect. Kikapcsolva a rendszer útján szól (Android 14-től bit-perfect, ha a
/// telefon engedi). A motor a következő számtól követi.
final usbDirectProvider = NotifierProvider<UsbDirectNotifier, bool>(UsbDirectNotifier.new);

class UsbDirectNotifier extends Notifier<bool> {
  static const _key = 'output.usbDirect';

  @override
  bool build() {
    final on = ref.watch(preferencesProvider).getBool(_key) ?? true;
    _apply(on);
    return on;
  }

  Future<void> set(bool on) async {
    state = on;
    _apply(on);
    await ref.read(preferencesProvider).setBool(_key, on);
  }

  /// A motornak; ha nem fut (tesztben), a beállítás attól még megmarad.
  static void _apply(bool on) {
    try {
      setUsbDirect(enabled: on);
    } on Object catch (_) {}
  }
}

/// A bit-perfect USB-lejátszás Android 14-től működik.
const bitPerfectMinSdk = 34;

/// A token az Android kulcstárolójával titkosítva.
final class SecureTokenStore implements TokenStore {
  const SecureTokenStore();
  static const _storage = FlutterSecureStorage();
  static const _key = 'vela.token';

  @override
  Future<String?> read() => _storage.read(key: _key);
  @override
  Future<void> write(String token) => _storage.write(key: _key, value: token);
  @override
  Future<void> clear() => _storage.delete(key: _key);
}

enum NetworkKind { wifi, mobile }

/// Wi-Fi (vagy vezetékes) vagy mobilnet. Ha nem dönthető el, mobilnetnek vesszük (takarékosabb).
final networkKindProvider = StreamProvider<NetworkKind>((ref) async* {
  final c = Connectivity();
  yield networkKindOf(await c.checkConnectivity());
  yield* c.onConnectivityChanged.map(networkKindOf);
});

NetworkKind networkKindOf(List<ConnectivityResult> r) =>
    r.contains(ConnectivityResult.wifi) || r.contains(ConnectivityResult.ethernet) ? NetworkKind.wifi : NetworkKind.mobile;

/// A szerverszámok formátuma Androidon: Wi-Fi-n a Wi-Fi-s, mobilneten a mobilos minőség.
/// (Az otthoni cím itt nem számít: VPN-en át mobilneten is magánhálózati cím lehet.)
String? androidStreamFormat(Ref ref) {
  final kind = ref.read(networkKindProvider).value ?? NetworkKind.wifi;
  return (kind == NetworkKind.wifi ? ref.read(streamQualityProvider) : ref.read(mobileQualityProvider)).format;
}
