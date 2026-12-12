import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:vela_api/vela_api.dart';

import 'library_data.dart';

/// A felfedezés oldal adatai (napi mixek, „Mert sokat hallgattad…”, ritkán hallgatott
/// kincsek).
final discoverProvider = FutureProvider.autoDispose<Discover>((ref) => load(ref, (api) => api.discover()));

/// A hangulat neve a felületen (chip, okok).
String moodLabel(Mood m) => switch (m) {
      Mood.calm => 'nyugodt',
      Mood.energy => 'pörgős',
      Mood.focus => 'fókusz',
      Mood.evening => 'esti',
    };

/// A javaslat okai magyarul: „hasonló tempó”, „azonos hangulat: nyugodt”, „92 BPM · 8A”…
List<String> reasonLabels(Suggestion s) {
  final out = <String>[];
  for (final r in s.reasons) {
    final label = switch (r) {
      'seed' => 'ebből indult',
      'tempo' => 'hasonló tempó',
      'key' => 'illő hangnem',
      'favorite' => 'kedvenced',
      'often' => 'gyakran hallgatod',
      'rare' => 'ritkán hallott',
      'similar' => 'hasonló hangzás',
      _ when r.startsWith('mood:') => switch (Mood.parse(r.substring(5))) {
          final m? => 'azonos hangulat: ${moodLabel(m)}',
          null => null,
        },
      _ => null,
    };
    if (label != null) out.add(label);
  }
  final tech = [if (s.bpm != null) '${s.bpm!.round()} BPM', if (s.camelot != null) s.camelot!].join(' · ');
  if (tech.isNotEmpty) out.add(tech);
  return out;
}

/// Darabszám ezres tagolással (nem törő szóközzel): `16 902`.
String groupedCount(int n) {
  final s = n.abs().toString();
  final b = StringBuffer(n < 0 ? '-' : '');
  for (var i = 0; i < s.length; i++) {
    if (i > 0 && (s.length - i) % 3 == 0) b.write('\u00A0');
    b.write(s[i]);
  }
  return b.toString();
}
