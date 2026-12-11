import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/painting.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:vela_ui/vela_ui.dart';

import 'player_controller.dart';

/// A háttér alapszíne borító nélkül (a tervben szereplő mélykék).
const fallbackCoverColor = Color(0xFF1D4E7A);

/// A borító uralkodó színe a háttérhez, a design rendszer korlátaival (legfeljebb 35%
/// világosság és 70% telítettség), hogy a szöveg mindig olvasható maradjon.
final coverColorProvider = FutureProvider.autoDispose.family<Color, String>((ref, path) async {
  final meta = await ref.watch(trackMetaProvider(path).future);
  final cover = meta.cover;
  if (cover == null) return fallbackCoverColor;
  return await dominantColor(cover) ?? fallbackCoverColor;
});

Future<Color?> dominantColor(Uint8List bytes) async {
  try {
    final codec = await ui.instantiateImageCodec(bytes, targetWidth: 32, targetHeight: 32);
    final frame = await codec.getNextFrame();
    final data = await frame.image.toByteData(format: ui.ImageByteFormat.rawRgba);
    frame.image.dispose();
    codec.dispose();
    if (data == null) return null;
    // A színes képpontok többet számítanak, a szürkék (szöveg, keret) kevesebbet.
    var r = 0.0, g = 0.0, b = 0.0, w = 0.0;
    for (var i = 0; i + 3 < data.lengthInBytes; i += 4) {
      final c = Color.fromARGB(255, data.getUint8(i), data.getUint8(i + 1), data.getUint8(i + 2));
      final hsv = HSVColor.fromColor(c);
      final weight = 0.05 + hsv.saturation * hsv.value;
      r += data.getUint8(i) * weight;
      g += data.getUint8(i + 1) * weight;
      b += data.getUint8(i + 2) * weight;
      w += weight;
    }
    if (w == 0) return null;
    final avg = Color.fromARGB(255, (r / w).round(), (g / w).round(), (b / w).round());
    return clampForBackground(avg);
  } catch (_) {
    return null;
  }
}

Color clampForBackground(Color c) {
  final hsl = HSLColor.fromColor(c);
  return hsl
      .withLightness(hsl.lightness.clamp(0.08, VelaColorTokens.coverBackgroundMaxLightness))
      .withSaturation(hsl.saturation.clamp(0.0, VelaColorTokens.coverBackgroundMaxSaturation))
      .toColor();
}
