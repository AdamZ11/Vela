import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_ui/vela_ui.dart';

import 'library/data.dart';
import 'login/login_page.dart';
import 'login/password_page.dart';
import 'login/splash.dart';
import 'server/session.dart';
import 'shell/nav.dart';
import 'shell/shell.dart';
import 'ui/widgets.dart';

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
      AsyncValue(value: LoggedIn()) => const _ShellWithSplash(key: ValueKey('zenetar')),
      AsyncValue(value: final LoggedOut s) => LoginPage(key: const ValueKey('belepes'), state: s),
      AsyncError() => const LoginPage(key: ValueKey('belepes'), state: LoggedOut()),
      _ => const SplashScreen(key: ValueKey('indulas')),
    };
    return AnimatedSwitcher(duration: const Duration(milliseconds: 250), child: page);
  }
}

/// A zenetár, amíg a kezdőlap betölt, az indítóképernyő alatt; utána 250 ms alatt áttűnik.
class _ShellWithSplash extends ConsumerStatefulWidget {
  const _ShellWithSplash({super.key});

  @override
  ConsumerState<_ShellWithSplash> createState() => _ShellWithSplashState();
}

class _ShellWithSplashState extends ConsumerState<_ShellWithSplash> {
  /// Az áttűnés után a képernyő ki is kerül a fából (ne fusson tovább az animációja).
  bool _gone = false;
  bool _loading = false;

  @override
  Widget build(BuildContext context) {
    final session = ref.watch(sessionProvider).value;
    final home = ref.watch(homeProvider);
    final ready = !home.isLoading || (session is LoggedIn && session.offline);
    if (!ready) _loading = true;
    // Ha már induláskor kész (gyorsítótárból), nincs mit áttűntetni.
    if (ready && !_loading) _gone = true;
    return Stack(fit: StackFit.expand, children: [
      const Shell(),
      if (!_gone)
        IgnorePointer(
          ignoring: ready,
          child: AnimatedOpacity(
            opacity: ready ? 0 : 1,
            duration: const Duration(milliseconds: 250),
            onEnd: () {
              if (ready && mounted) setState(() => _gone = true);
            },
            child: const SplashScreen(),
          ),
        ),
    ]);
  }
}
