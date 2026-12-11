import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:vela_engine/vela_engine.dart';

/// A kimenet beállításai: melyik eszközre szól, és meddig tartsa meg szünetben.
final class OutputSettings {
  const OutputSettings({this.deviceId, this.hold = defaultHold});

  static const defaultHold = HoldPolicy.forDuration(Duration(seconds: 30));

  /// `null`: a Windows alapértelmezett kimenete.
  final String? deviceId;
  final HoldPolicy hold;

  OutputSettings copyWith({String? Function()? deviceId, HoldPolicy? hold}) =>
      OutputSettings(deviceId: deviceId != null ? deviceId() : this.deviceId, hold: hold ?? this.hold);
}

/// A beállítások tárolója; az app indulásakor töltjük be (lásd `main`).
final preferencesProvider = Provider<SharedPreferencesWithCache>(
  (ref) => throw UnimplementedError('A main() adja meg.'),
);

final outputSettingsProvider = NotifierProvider<OutputSettingsNotifier, OutputSettings>(OutputSettingsNotifier.new);

class OutputSettingsNotifier extends Notifier<OutputSettings> {
  static const _deviceKey = 'output.device';
  static const _holdKey = 'output.holdMs';

  @override
  OutputSettings build() {
    final prefs = ref.watch(preferencesProvider);
    final hold = prefs.getInt(_holdKey);
    return OutputSettings(
      deviceId: prefs.getString(_deviceKey),
      hold: hold == null ? OutputSettings.defaultHold : HoldPolicy.fromMillis(hold),
    );
  }

  Future<void> setDevice(String? id) async {
    state = state.copyWith(deviceId: () => id);
    final prefs = ref.read(preferencesProvider);
    if (id == null) {
      await prefs.remove(_deviceKey);
    } else {
      await prefs.setString(_deviceKey, id);
    }
  }

  Future<void> setHold(HoldPolicy hold) async {
    state = state.copyWith(hold: hold);
    await ref.read(preferencesProvider).setInt(_holdKey, hold.millis);
  }
}

/// A szerverről játszott számok minősége távoli eléréskor (otthon mindig az eredeti).
enum StreamQuality {
  original(null, 'Eredeti'),
  flac('flac', 'FLAC 16/48'),
  opus256('opus256', 'Opus 256');

  const StreamQuality(this.format, this.label);

  /// A szerver `format` paramétere (`null`: az eredeti fájl).
  final String? format;
  final String label;
}

final streamQualityProvider = NotifierProvider<StreamQualityNotifier, StreamQuality>(StreamQualityNotifier.new);

class StreamQualityNotifier extends Notifier<StreamQuality> {
  static const _key = 'stream.quality';

  @override
  StreamQuality build() {
    final name = ref.watch(preferencesProvider).getString(_key);
    return StreamQuality.values.where((q) => q.name == name).firstOrNull ?? StreamQuality.original;
  }

  Future<void> set(StreamQuality q) async {
    state = q;
    await ref.read(preferencesProvider).setString(_key, q.name);
  }
}

/// Az albumok nézete és rendezése (megjegyzi az app).
enum AlbumView { grid, list }

enum AlbumSort {
  added('Nemrég hozzáadva'),
  title('Cím'),
  artist('Előadó'),
  year('Év');

  const AlbumSort(this.label);
  final String label;
}

@immutable
final class AlbumPrefs {
  const AlbumPrefs({this.view = AlbumView.grid, this.sort = AlbumSort.added});
  final AlbumView view;
  final AlbumSort sort;
}

final albumPrefsProvider = NotifierProvider<AlbumPrefsNotifier, AlbumPrefs>(AlbumPrefsNotifier.new);

class AlbumPrefsNotifier extends Notifier<AlbumPrefs> {
  static const _viewKey = 'albums.view';
  static const _sortKey = 'albums.sort';

  @override
  AlbumPrefs build() {
    final prefs = ref.watch(preferencesProvider);
    return AlbumPrefs(
      view: prefs.getString(_viewKey) == 'list' ? AlbumView.list : AlbumView.grid,
      sort: AlbumSort.values.where((s) => s.name == prefs.getString(_sortKey)).firstOrNull ?? AlbumSort.added,
    );
  }

  Future<void> setView(AlbumView v) async {
    state = AlbumPrefs(view: v, sort: state.sort);
    await ref.read(preferencesProvider).setString(_viewKey, v.name);
  }

  Future<void> setSort(AlbumSort s) async {
    state = AlbumPrefs(view: state.view, sort: s);
    await ref.read(preferencesProvider).setString(_sortKey, s.name);
  }
}
