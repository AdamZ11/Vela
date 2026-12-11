import 'dart:async';

import 'package:shared_preferences/shared_preferences.dart';

/// A legutóbb látott borítók (a kezdőlapról), az indítóképernyő rácsához.
const splashCoversKey = 'splash.covers';

/// A kezdőlap borítóit elmenti a következő indításhoz.
void rememberSplashCovers(SharedPreferencesWithCache prefs, Iterable<String?> ids) {
  final list = ids.whereType<String>().toSet().take(24).toList();
  if (list.isEmpty) return;
  unawaited(prefs.setStringList(splashCoversKey, list));
}
