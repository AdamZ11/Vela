import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart';

import 'src/app.dart';
import 'src/media_session.dart';
import 'src/platform.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  await initVelaEngine();
  final (prefs, deviceName, sdk) = await (
    SharedPreferencesWithCache.create(cacheOptions: const SharedPreferencesWithCacheOptions()),
    androidDeviceName(),
    androidSdkInt(),
  ).wait;
  final container = ProviderContainer(overrides: [
    preferencesProvider.overrideWithValue(prefs),
    tokenStoreProvider.overrideWithValue(const SecureTokenStore()),
    deviceNameProvider.overrideWithValue(deviceName),
    sdkIntProvider.overrideWithValue(sdk),
    // Wi-Fi-n a Wi-Fi-s, mobilneten a mobilos minőség (alapból FLAC 16/48).
    streamFormatProvider.overrideWith((ref) => (_) => androidStreamFormat(ref)),
  ]);
  // A hálózat típusát folyamatosan figyeljük (a következő szám már ehhez igazodik).
  container.listen(networkKindProvider, (_, _) {});
  // A saját USB-meghajtó beállítása a motornak (az első szám előtt).
  container.read(usbDirectProvider);
  unawaited(startMediaSession(container).catchError((Object e) => debugPrint('Médiavezérlők: $e')));
  runApp(UncontrolledProviderScope(container: container, child: const VelaApp()));
}
