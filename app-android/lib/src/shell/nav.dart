/// Navigáció: négy fül (Kezdőlap, Felfedezés, Keresés, Gyűjteményem), mindegyik saját
/// oldalveremmel; a Most
/// szól és a Beállítások a teljes képernyőn, a fülek fölött nyílik.
library;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';

enum ShellTab { home, discover, search, library }

/// Az app gyökér-navigátora (a fülek fölötti oldalakhoz).
final rootNavigatorKey = GlobalKey<NavigatorState>();

/// A fülek navigátorai.
final tabNavigatorKeys = {for (final t in ShellTab.values) t: GlobalKey<NavigatorState>()};

final shellTabProvider = NotifierProvider<ShellTabController, ShellTab>(ShellTabController.new);

class ShellTabController extends Notifier<ShellTab> {
  @override
  ShellTab build() => ShellTab.home;

  /// Fülváltás; a már kiválasztott fülre koppintva a fül első oldalára ugrik.
  void select(ShellTab tab) {
    if (tab == state) {
      tabNavigatorKeys[tab]?.currentState?.popUntil((r) => r.isFirst);
    }
    state = tab;
  }
}

/// Egy oldal megnyitása a jelenlegi fülön (a fölötte lévő teljes képernyős oldalak bezárulnak).
void openPage(WidgetRef ref, Widget page, {ShellTab? tab}) {
  rootNavigatorKey.currentState?.popUntil((r) => r.isFirst);
  if (tab != null) ref.read(shellTabProvider.notifier).select(tab);
  final nav = tabNavigatorKeys[tab ?? ref.read(shellTabProvider)]?.currentState;
  nav?.push(pageRoute(page));
}

/// Oldalváltás (jobbról csúszik be).
Route<T> pageRoute<T>(Widget page) => MaterialPageRoute<T>(builder: (_) => page);
