/// A számlisták oszlop szerinti rendezése (mindkét appban) és az elemzés adatainak formája.
library;

import 'package:flutter/foundation.dart' show immutable;
import 'package:flutter/painting.dart';
import 'package:vela_api/vela_api.dart';

/// Hangosság magyar formában: `−7,3`.
String formatDb(double v) => v.toStringAsFixed(1).replaceAll('.', ',').replaceAll('-', '−');

/// A Camelot-kerék színe (12 óra, a B-sor világosabb).
Color camelotColor(String code) {
  final n = int.tryParse(code.replaceAll(RegExp('[^0-9]'), '')) ?? 1;
  return HSLColor.fromAHSL(1, ((n - 1) * 30 + 20) % 360, 0.7, code.endsWith('B') ? 0.72 : 0.64).toColor();
}

/// A számlista oszlopai, amelyek szerint rendezni lehet; a [key] a szerver `by` paramétere.
enum TrackColumn {
  title('title'),
  album('album'),
  bpm('bpm'),
  key('key'),
  loudness('loudness'),
  format('format'),
  duration('duration');

  const TrackColumn(this.param);
  final String param;
}

/// Oszlop szerinti rendezés: egyszerre mindig csak egy oszlop szerint.
@immutable
final class ColumnSort {
  const ColumnSort(this.column, {this.descending = false});
  final TrackColumn column;
  final bool descending;

  /// Kattintás az oszlopfejen: növekvő → csökkenő → alapértelmezett (`null`).
  static ColumnSort? next(ColumnSort? current, TrackColumn column) {
    if (current == null || current.column != column) return ColumnSort(column);
    if (!current.descending) return ColumnSort(column, descending: true);
    return null;
  }

  @override
  bool operator ==(Object other) => other is ColumnSort && other.column == column && other.descending == descending;
  @override
  int get hashCode => Object.hash(column, descending);
}

int _camelotRank(String? code) {
  if (code == null) return -1;
  final n = int.tryParse(code.replaceAll(RegExp('[^0-9]'), ''));
  return n == null ? -1 : n * 2 + (code.endsWith('B') ? 1 : 0);
}

int _qualityRank(Quality q) => switch (q) {
      Quality.dsd => 4,
      Quality.hires => 3,
      Quality.mqa => 3,
      Quality.cd => 2,
      _ => 1,
    };

/// A számok sorrendje (az eredeti indexek) a [sort] szerint; `null`: az eredeti sorrend.
/// A hiányzó értékek (pl. nem elemzett szám) mindkét irányban a végére kerülnek.
List<int> sortedOrder(List<Track> tracks, ColumnSort? sort) {
  final order = [for (var i = 0; i < tracks.length; i++) i];
  if (sort == null) return order;
  Comparable<Object>? value(Track t) => switch (sort.column) {
        TrackColumn.title => t.title.toLowerCase(),
        TrackColumn.album => t.albumTitle.toLowerCase(),
        TrackColumn.bpm => t.bpm,
        TrackColumn.key => t.camelot == null ? null : _camelotRank(t.camelot),
        TrackColumn.loudness => t.loudness,
        TrackColumn.format => _qualityRank(t.quality) * 1e12 + t.sampleRate * 100 + (t.bits ?? 0),
        TrackColumn.duration => t.durationMs,
      } as Comparable<Object>?;
  order.sort((a, b) {
    final va = value(tracks[a]), vb = value(tracks[b]);
    if (va == null || vb == null) {
      if (va == null && vb == null) return a.compareTo(b);
      return va == null ? 1 : -1;
    }
    final r = va.compareTo(vb);
    return r != 0 ? (sort.descending ? -r : r) : a.compareTo(b);
  });
  return order;
}

/// Egy lista borítómozaikjának rácsa (oszlop, sor) a különböző borítók számából: 4 → 2×2,
/// 8 → 4×2, 16 → 4×4, 32 → 8×4 (legfeljebb 32); kevesebb borítónál a kisebb lépcső, négynél
/// kevesebbnél egy borító. Kis méretben (oldalsáv, menü, sor) legfeljebb 2×2.
(int, int) mosaicGrid(int count, double size) {
  final max = size < 80 ? 4 : (size < 140 ? 16 : 32);
  if (count >= 32 && max >= 32) return (8, 4);
  if (count >= 16 && max >= 16) return (4, 4);
  if (count >= 8 && max >= 8) return (4, 2);
  if (count >= 4) return (2, 2);
  return (1, 1);
}
