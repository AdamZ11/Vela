import 'dart:io';

import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:media_kit/media_kit.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart';

import 'src/app.dart';
import 'src/server/dpapi_token_store.dart';
import 'src/setup/installer.dart';
import 'src/setup/setup_app.dart';

Future<void> main(List<String> args) async {
  WidgetsFlutterBinding.ensureInitialized();
  // Az ablak az első képkockánál jelenik meg: ez legyen sötét, ne üres (fehér) kép.
  runApp(const ColoredBox(color: Color(0xFF08080A)));
  // A videók képéhez (libmpv); csak betölti a könyvtárat, lejátszó még nincs.
  MediaKit.ensureInitialized();
  await initVelaEngine();
  // Telepítő mód (a Vela-Setup indítja, vagy az eltávolítás): a telepítő képernyői.
  if (SetupArgs.parse(args) case final setup?) {
    // A munkamappa ne a cserélendő Vela-mappában legyen (különben nem nevezhető át).
    Directory.current = Directory.systemTemp;
    runApp(SetupApp(args: setup, system: const WindowsIntegration(), source: File(Platform.resolvedExecutable).parent.path));
    return;
  }
  final prefs = await SharedPreferencesWithCache.create(cacheOptions: const SharedPreferencesWithCacheOptions());
  runApp(ProviderScope(
    overrides: [
      preferencesProvider.overrideWithValue(prefs),
      tokenStoreProvider.overrideWithValue(platformTokenStore(prefs)),
    ],
    child: const VelaApp(),
  ));
}
