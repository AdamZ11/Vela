import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:vela_engine/vela_engine.dart';

import 'session.dart';

/// A kimenet beállításai: melyik eszközre szól, meddig tartsa meg szünetben, és ASIO-n hogyan
/// menjen a DSD.
final class OutputSettings {
  const OutputSettings({this.deviceId, this.hold = defaultHold, this.nativeDsd = true});

  static const defaultHold = HoldPolicy.forDuration(Duration(seconds: 30));

  /// `null`: a Windows alapértelmezett kimenete; `asio:<név>`: ASIO-meghajtó.
  final String? deviceId;
  final HoldPolicy hold;

  /// ASIO-n a DSD natívan menjen, ha a meghajtó tudja (különben DoP). WASAPI-n mindig DoP.
  final bool nativeDsd;

  /// ASIO-meghajtón szól (különben WASAPI kizárólagos mód).
  bool get asio => isAsioDevice(deviceId);

  OutputSettings copyWith({String? Function()? deviceId, HoldPolicy? hold, bool? nativeDsd}) => OutputSettings(
        deviceId: deviceId != null ? deviceId() : this.deviceId,
        hold: hold ?? this.hold,
        nativeDsd: nativeDsd ?? this.nativeDsd,
      );
}

/// A beállítások tárolója; az app indulásakor töltjük be (lásd `main`).
final preferencesProvider = Provider<SharedPreferencesWithCache>(
  (ref) => throw UnimplementedError('A main() adja meg.'),
);

final outputSettingsProvider = NotifierProvider<OutputSettingsNotifier, OutputSettings>(OutputSettingsNotifier.new);

class OutputSettingsNotifier extends Notifier<OutputSettings> {
  static const _deviceKey = 'output.device';
  static const _holdKey = 'output.holdMs';
  static const _nativeDsdKey = 'output.nativeDsd';

  @override
  OutputSettings build() {
    final prefs = ref.watch(preferencesProvider);
    final hold = prefs.getInt(_holdKey);
    return OutputSettings(
      deviceId: prefs.getString(_deviceKey),
      hold: hold == null ? OutputSettings.defaultHold : HoldPolicy.fromMillis(hold),
      nativeDsd: prefs.getBool(_nativeDsdKey) ?? true,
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

  Future<void> setNativeDsd(bool native) async {
    state = state.copyWith(nativeDsd: native);
    await ref.read(preferencesProvider).setBool(_nativeDsdKey, native);
  }
}

/// A szerverről játszott számok minősége távoli eléréskor (otthon mindig az eredeti).
enum StreamQuality {
  original(null, 'Eredeti'),
  flac('flac', 'FLAC 16/48'),
  opus256('opus256', 'Opus 256'),
  opus128('opus128', 'Opus 128');

  const StreamQuality(this.format, this.label);

  /// A szerver `format` paramétere (`null`: az eredeti fájl).
  final String? format;
  final String label;
}

/// A távoli (Windows) / Wi-Fi-s (Android) minőség; alapból az eredeti fájl.
final streamQualityProvider = NotifierProvider<StreamQualityNotifier, StreamQuality>(StreamQualityNotifier.new);

/// A minőség mobilneten (Android); alapból FLAC 16/48.
final mobileQualityProvider = NotifierProvider<StreamQualityNotifier, StreamQuality>(
  () => StreamQualityNotifier(key: 'stream.quality.mobile', fallback: StreamQuality.flac),
);

/// Az új szerverszámok `format` paramétere a szerver címe alapján (`null`: az eredeti fájl).
/// Alapból: otthoni hálózaton az eredeti, különben a beállított minőség. Az Android-app a
/// hálózat típusa (Wi-Fi vagy mobilnet) szerint felülírja.
final streamFormatProvider = Provider<String? Function(Uri server)>((ref) {
  return (server) => isHomeNetwork(server) ? null : ref.read(streamQualityProvider).format;
});

class StreamQualityNotifier extends Notifier<StreamQuality> {
  StreamQualityNotifier({this.key = 'stream.quality', this.fallback = StreamQuality.original});

  final String key;
  final StreamQuality fallback;

  @override
  StreamQuality build() {
    final name = ref.watch(preferencesProvider).getString(key);
    return StreamQuality.values.where((q) => q.name == name).firstOrNull ?? fallback;
  }

  Future<void> set(StreamQuality q) async {
    state = q;
    await ref.read(preferencesProvider).setString(key, q.name);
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

/// Automatikus folytatás: a sor végén hasonló számok jönnek a szerverről (alapból be).
final autoContinueProvider = NotifierProvider<AutoContinueNotifier, bool>(AutoContinueNotifier.new);

class AutoContinueNotifier extends Notifier<bool> {
  static const _key = 'player.autoContinue';

  @override
  bool build() => ref.watch(preferencesProvider).getBool(_key) ?? true;

  Future<void> set(bool on) async {
    state = on;
    await ref.read(preferencesProvider).setBool(_key, on);
  }
}

/// Az Automix beállításai az eszközön: be van-e kapcsolva (alapból ki: a lejátszás így végig
/// bit-perfect) és az átmenet hossza másodpercben (2–16, alapból 8).
final class AutomixSettings {
  const AutomixSettings({this.on = false, this.length = 8});
  final bool on;
  final int length;

  static const minLength = 2;
  static const maxLength = 16;
}

final automixSettingsProvider = NotifierProvider<AutomixSettingsNotifier, AutomixSettings>(AutomixSettingsNotifier.new);

class AutomixSettingsNotifier extends Notifier<AutomixSettings> {
  static const _onKey = 'player.automix';
  static const _lengthKey = 'player.automixLength';

  @override
  AutomixSettings build() {
    final p = ref.watch(preferencesProvider);
    final length = (p.getInt(_lengthKey) ?? 8).clamp(AutomixSettings.minLength, AutomixSettings.maxLength);
    return AutomixSettings(on: p.getBool(_onKey) ?? false, length: length);
  }

  Future<void> setOn(bool on) async {
    state = AutomixSettings(on: on, length: state.length);
    await ref.read(preferencesProvider).setBool(_onKey, on);
  }

  Future<void> toggle() => setOn(!state.on);

  Future<void> setLength(int seconds) async {
    final length = seconds.clamp(AutomixSettings.minLength, AutomixSettings.maxLength);
    state = AutomixSettings(on: state.on, length: length);
    await ref.read(preferencesProvider).setInt(_lengthKey, length);
  }
}
