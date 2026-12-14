import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import 'login/login_page.dart';
import 'shell/nav.dart';
import 'shell/shell.dart';

class VelaApp extends ConsumerWidget {
  const VelaApp({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) => MaterialApp(
        title: 'Vela',
        debugShowCheckedModeBanner: false,
        theme: VelaTheme.dark(),
        // A sziget minden képernyő fölött (saját rétegen, hogy a gombjai működjenek).
        builder: (context, child) => Stack(children: [
          child!,
          Overlay(initialEntries: [OverlayEntry(builder: (_) => const ToastHost())]),
        ]),
        home: const _Root(),
      );
}

/// Indítás → belépés, kötelező jelszócsere, vagy a zenetár.
class _Root extends ConsumerWidget {
  const _Root();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    ref.listen(sessionProvider, (prev, next) {
      // Kilépéskor (vagy másik fiókkal) tiszta lappal indul a zenetár.
      if (next.value is! LoggedIn) {
        ref.invalidate(navProvider);
        ref.invalidate(nowPlayingOpenProvider);
        ref.invalidate(homeProvider);
        ref.invalidate(favoritesProvider);
        ref.invalidate(serverInfoProvider);
      }
    });
    final session = ref.watch(sessionProvider);
    final Widget page = switch (session) {
      AsyncValue(value: final LoggedIn s) when s.user.mustChangePassword => const ForcedPasswordPage(key: ValueKey('jelszo')),
      AsyncValue(value: LoggedIn()) => const Shell(key: ValueKey('zenetar')),
      AsyncValue(value: final LoggedOut s) => LoginPage(key: const ValueKey('belepes'), state: s),
      AsyncError() => const LoginPage(key: ValueKey('belepes'), state: LoggedOut()),
      _ => const ColoredBox(key: ValueKey('indulas'), color: Color(0xFF08080A)),
    };
    // Egyetlen indítóképernyő a lap fölött: a munkamenet ellenőrzése és a kezdőlap betöltése
    // alatt végig ugyanaz fut (nem indul újra), aztán egyszer tűnik el.
    final splash = switch (session) {
      AsyncValue(value: final LoggedIn s) when !s.user.mustChangePassword =>
        ref.watch(homeProvider.select((h) => h.isLoading)) && !s.offline,
      AsyncValue(hasValue: true) || AsyncError() => false,
      _ => true,
    };
    return Stack(fit: StackFit.expand, children: [
      AnimatedSwitcher(duration: const Duration(milliseconds: 250), child: page),
      _SplashOverlay(show: splash),
    ]);
  }
}

/// Az indítóképernyő, amíg [show]; utána 250 ms alatt áttűnik, és kikerül a fából. Ha induláskor
/// sem kell (például gyorsítótárból minden kész), meg sem jelenik.
class _SplashOverlay extends StatefulWidget {
  const _SplashOverlay({required this.show});
  final bool show;

  @override
  State<_SplashOverlay> createState() => _SplashOverlayState();
}

class _SplashOverlayState extends State<_SplashOverlay> {
  late bool _gone = !widget.show;

  @override
  Widget build(BuildContext context) {
    // Egyszer tűnik el: ha később megint töltés van (például frissítés), nem jön vissza.
    if (_gone) return const SizedBox.shrink();
    return IgnorePointer(
      ignoring: !widget.show,
      child: AnimatedOpacity(
        opacity: widget.show ? 1 : 0,
        duration: const Duration(milliseconds: 250),
        onEnd: () {
          if (!widget.show && mounted) setState(() => _gone = true);
        },
        child: const SplashScreen(),
      ),
    );
  }
}
