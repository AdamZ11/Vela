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
