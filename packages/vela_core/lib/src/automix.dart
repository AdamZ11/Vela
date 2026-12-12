/// Az Automix feliratai (a két app közösen használja).
library;

import 'package:vela_api/vela_api.dart' as api;

import 'player_controller.dart';
import 'settings.dart';

String _secs(double s) => '${s.round()} mp';

String _bpm(double b) => b.round().toString();

/// „m:ss” egy másodpercben adott időből.
String clockLabel(double secs) {
  final s = secs.floor();
  return '${s ~/ 60}:${(s % 60).toString().padLeft(2, '0')}';
}

/// A tempó és a hangnem: „92 → 94 BPM · 8A → 9A” (ami ismert).
String _tempoKey(api.AutomixStep s) {
  final parts = <String>[];
  if (s.fromBpm != null && s.toBpm != null) {
    parts.add('${_bpm(s.fromBpm!)} → ${_bpm(s.toBpm!)} BPM');
  } else if (s.toBpm != null) {
    parts.add('${_bpm(s.toBpm!)} BPM');
  }
  if (s.fromKey != null && s.toKey != null) {
    parts.add('${s.fromKey} → ${s.toKey}');
  } else if (s.toKey != null) {
    parts.add(s.toKey!);
  }
  return parts.join(' · ');
}

/// Az átmenet sora a lejátszási sorban két szám között, vagy `null`, ha nincs mit mutatni
/// (egy album egymást követő számai: ott az eredeti átmenet szól, ez a természetes).
String? automixStepLabel(api.AutomixStep s) {
  final extra = _tempoKey(s);
  final tail = extra.isEmpty ? '' : ' · $extra';
  return switch (s.kind) {
    api.TransitionKind.mix => '${_secs(s.length ?? 8)} átúsztatás$tail',
    api.TransitionKind.short => s.fromKey != null && s.toKey != null
        ? '${_secs(s.length ?? 3)} rövid átúsztatás · ${s.fromKey} → ${s.toKey} ütközik'
        : '${_secs(s.length ?? 3)} rövid átúsztatás · ütköző hangnem',
    api.TransitionKind.format => 'bit-perfect váltás · eltérő formátum',
    api.TransitionKind.album || api.TransitionKind.none => null,
  };
}

/// Az Automix rövid leírása: „8 mp · tempó- és hangnem-illesztés”.
String automixSummary(AutomixSettings settings, AutomixView view) {
  final matching = switch ((view.tempoMatch, view.keyMatch)) {
    (true, true) => ' · tempó- és hangnem-illesztés',
    (true, false) => ' · tempóillesztés',
    (false, true) => ' · hangnem-illesztés',
    (false, false) => '',
  };
  return '${settings.length} mp$matching';
}

/// A szóló szám utáni átmenet: „Automix 3:42-kor átúsztat”.
String? nextTransitionText(PlayerViewState s) {
  final step = s.nextTransition;
  if (step?.outAt == null) return null;
  return 'Automix ${clockLabel(step!.outAt!)}-kor átúsztat';
}

/// Átmenet közben: „5 / 8 mp · 92 → 94 BPM · 8A → 9A”.
String transitionProgressText(ActiveTransition a, Duration position) {
  final total = a.length.inMicroseconds / 1e6;
  final done = ((position - a.start).inMicroseconds / 1e6).clamp(0.0, total);
  final extra = a.step == null ? '' : _tempoKey(a.step!);
  return '${done.round()} / ${total.round()} mp${extra.isEmpty ? '' : ' · $extra'}';
}

/// Az átmenet haladása 0–1 között.
double transitionProgress(ActiveTransition a, Duration position) {
  final total = a.length.inMicroseconds;
  if (total <= 0) return 1;
  return ((position - a.start).inMicroseconds / total).clamp(0.0, 1.0);
}

/// Az átmenet szakasza a folyamatjelzőn (a hossz arányában), és hogy épp most szól-e: a
/// következő átmenet a szám végén, átmenet közben az eleje.
((double, double), bool)? automixHighlight(PlayerViewState s) {
  final d = s.duration?.inMicroseconds ?? 0;
  if (d <= 0) return null;
  final active = s.automix.active;
  if (active != null && active.to == s.index) {
    final a = active.start.inMicroseconds / d;
    return ((a, a + active.length.inMicroseconds / d), true);
  }
  final step = s.nextTransition;
  if (step?.outAt == null) return null;
  final a = step!.outAt! * 1e6 / d;
  return ((a, a + (step.length ?? 0) * 1e6 / d), false);
}
