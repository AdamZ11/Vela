import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart';

import 'src/app.dart';
import 'src/server/dpapi_token_store.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  await initVelaEngine();
  final prefs = await SharedPreferencesWithCache.create(cacheOptions: const SharedPreferencesWithCacheOptions());
  runApp(ProviderScope(
    overrides: [
      preferencesProvider.overrideWithValue(prefs),
      tokenStoreProvider.overrideWithValue(platformTokenStore(prefs)),
    ],
    child: const VelaApp(),
  ));
}
