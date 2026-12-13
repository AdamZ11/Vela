import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'session.dart';

/// Egy szám hullámformája az idősávhoz (0–255 közötti sávmagasságok); `null`, ha a szerver nem
/// tudja kiszámolni (nincs ffmpeg). A sikeres eredményt megtartja, amíg az app fut.
final waveformProvider = FutureProvider.autoDispose.family<List<int>?, int>((ref, trackId) async {
  final peaks = await ref.watch(apiProvider).waveform(trackId);
  ref.keepAlive();
  return peaks;
});
