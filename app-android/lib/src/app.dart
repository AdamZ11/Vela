/// Az app gyökere: indítóképernyő → belépés (vagy kötelező jelszócsere) → a zenetár.
library;

import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import 'library/library_page.dart';
import 'shell/nav.dart';
import 'shell/shell.dart';
import 'start/login_page.dart';

class VelaApp extends ConsumerWidget {
  const VelaApp({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) => AnnotatedRegion<SystemUiOverlayStyle>(
        value: const SystemUiOverlayStyle(
          statusBarColor: Colors.transparent,
          statusBarIconBrightness: Brightness.light,
          systemNavigationBarColor: Colors.transparent,
          systemNavigationBarIconBrightness: Brightness.light,
        ),
        child: MaterialApp(
          title: 'Vela',
          debugShowCheckedModeBanner: false,
          theme: VelaTheme.dark(),
          navigatorKey: rootNavigatorKey,
          // A sziget minden képernyő fölött (saját rétegen, hogy a gombja működjön).
          builder: (context, child) => Stack(children: [
            child!,
            Overlay(initialEntries: [OverlayEntry(builder: (_) => const SafeArea(child: ToastHost()))]),
          ]),
          home: const _Root(),
        ),
      );
}

class _Root extends ConsumerWidget {
  const _Root();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    ref.listen(sessionProvider, (prev, next) {
      // Kilépéskor (vagy másik fiókkal) tiszta lappal indul a zenetár.
      if (next.value is! LoggedIn) {
        ref.invalidate(shellTabProvider);
        ref.invalidate(libraryTabProvider);
        ref.invalidate(homeProvider);
        ref.invalidate(favoritesProvider);
        ref.invalidate(serverInfoProvider);
        ref.invalidate(playlistsProvider);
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

/// A zenetár, amíg a kezdőlap betölt, az indítóképernyő alatt; utána áttűnik.
class _ShellWithSplash extends ConsumerStatefulWidget {
  const _ShellWithSplash({super.key});

  @override
  ConsumerState<_ShellWithSplash> createState() => _ShellWithSplashState();
}

class _ShellWithSplashState extends ConsumerState<_ShellWithSplash> {
  bool _gone = false;
  bool _loading = false;

  @override
  Widget build(BuildContext context) {
    final session = ref.watch(sessionProvider).value;
    final home = ref.watch(homeProvider);
    final ready = !home.isLoading || (session is LoggedIn && session.offline);
    if (!ready) _loading = true;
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
