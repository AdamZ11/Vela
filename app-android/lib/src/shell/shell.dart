/// A bejelentkezett app kerete: a három fül saját oldalveremmel, felettük a mini lejátszó
/// (M1 kártya), alul a menüsor; kapcsolat nélkül felül hibasáv.
library;

import 'dart:async';
import 'dart:ui';

import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../discover/discover_page.dart';
import '../home/home_page.dart';
import '../library/library_page.dart';
import '../now/connect_sheet.dart';
import '../now/now_playing.dart';
import '../search/search_page.dart';
import '../videos/videos_page.dart';
import '../widgets.dart';
import 'nav.dart';

class Shell extends ConsumerWidget {
  const Shell({super.key});

  static const _pages = {ShellTab.home: HomePage(), ShellTab.discover: DiscoverPage(), ShellTab.search: SearchPage(), ShellTab.library: LibraryPage()};

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final tab = ref.watch(shellTabProvider);
    final hasQueue = ref.watch(playerProvider.select((s) => s.hasQueue));
    // A Connect kapcsolata az app életéig él (az értesítései a lejátszó üzenetei között jönnek).
    ref.listen(connectProvider, (_, _) {});
    ref.listen(playerProvider.select((s) => s.notice), (_, n) {
      if (n != null) ref.read(toastProvider.notifier).show(n.text, tone: ToastTone.info);
    });
    return PopScope(
      canPop: false,
      onPopInvokedWithResult: (didPop, _) {
        if (didPop) return;
        final nav = tabNavigatorKeys[tab]!.currentState;
        if (nav != null && nav.canPop()) {
          nav.pop();
        } else if (tab != ShellTab.home) {
          ref.read(shellTabProvider.notifier).select(ShellTab.home);
        } else {
          SystemNavigator.pop();
        }
      },
      child: Scaffold(
        backgroundColor: const Color(0xFF060609),
        extendBody: true,
        body: Stack(
          children: [
            Positioned.fill(
              child: IndexedStack(
                index: tab.index,
                children: [for (final t in ShellTab.values) Navigator(key: tabNavigatorKeys[t], onGenerateRoute: (_) => pageRoute(_pages[t]!))],
              ),
            ),
            const Positioned(left: 0, right: 0, top: 0, child: _OfflineBanner()),
          ],
        ),
        bottomNavigationBar: Column(mainAxisSize: MainAxisSize.min, children: [if (hasQueue) const MiniPlayer(), const _TabBar()]),
      ),
    );
  }
}

class _TabBar extends ConsumerWidget {
  const _TabBar();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final tab = ref.watch(shellTabProvider);
    return _frosted(
      Container(
        decoration: const BoxDecoration(
          color: Color(0xE6060609),
          border: Border(top: BorderSide(color: Color(0x0FFFFFFF))),
        ),
        child: SafeArea(
          top: false,
          child: SizedBox(
            height: 62,
            child: Row(
              children: [
                for (final (t, icon, label) in const [
                  (ShellTab.home, VelaIcons.home, 'Kezdőlap'),
                  (ShellTab.discover, VelaIcons.sparkle, 'Felfedezés'),
                  (ShellTab.search, VelaIcons.search, 'Keresés'),
                  (ShellTab.library, VelaIcons.disc, 'Gyűjteményem'),
                ])
                  Expanded(
                    child: Semantics(
                      selected: t == tab,
                      button: true,
                      label: label,
                      child: InkResponse(
                        onTap: () => ref.read(shellTabProvider.notifier).select(t),
                        child: Column(
                          mainAxisAlignment: MainAxisAlignment.center,
                          children: [
                            VelaSvgIcon(icon, size: 24, color: t == tab ? c.textPrimary : c.textMuted),
                            const SizedBox(height: 4),
                            Text(
                              label,
                              style: VelaTypography.caption.copyWith(
                                color: t == tab ? c.textPrimary : c.textMuted,
                                fontWeight: t == tab ? FontWeight.w600 : FontWeight.w400,
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                  ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// Homályosított háttér (a menüsor alatt a tartalom elmosódik).
Widget _frosted(Widget child) => ClipRect(
  child: BackdropFilter(filter: ImageFilter.blur(sigmaX: 20, sigmaY: 20), child: child),
);

/// Mini lejátszó (M1): borító, cím, előadó · formátum, jobbra a kimenet és a szünet; felül
/// vékony haladássáv. Koppintás: Most szól; felfelé húzás is.
class MiniPlayer extends ConsumerWidget {
  const MiniPlayer({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final s = ref.watch(playerProvider);
    final item = s.current ?? s.queue.firstOrNull;
    if (item == null) return const SizedBox.shrink();
    final view = ref.watch(trackViewProvider(item));
    final t = item.track;
    final total = s.duration?.inMilliseconds ?? 0;
    final progress = total > 0 ? (s.position.inMilliseconds / total).clamp(0.0, 1.0) : 0.0;
    final usb = isBitPerfectUsb(s);
    final format = miniFormat(s, view);
    return Padding(
      padding: const EdgeInsets.fromLTRB(8, 0, 8, 2),
      child: NowPlayingDragArea(
        opening: true,
        // Videónál a koppintás a videót nyitja (a kép ott van).
        onTap: () => item.video != null ? openVideo(context, item.video!.id) : openNowPlaying(context),
        child: ClipRRect(
          borderRadius: BorderRadius.circular(14),
          child: BackdropFilter(
            filter: ImageFilter.blur(sigmaX: 24, sigmaY: 24),
            child: Container(
              height: 64,
              color: const Color(0xB822222C),
              child: Stack(
                children: [
                  Row(
                    children: [
                      const SizedBox(width: 8),
                      Hero(
                        tag: 'now-cover',
                        transitionOnUserGestures: true,
                        child: t != null ? Cover(t.cover, size: 48, radius: 9) : CoverBox(image: view.cover, size: 48, radius: 9),
                      ),
                      const SizedBox(width: 12),
                      Expanded(
                        child: Column(
                          mainAxisAlignment: MainAxisAlignment.center,
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Text(
                              view.title,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary),
                            ),
                            const SizedBox(height: 2),
                            Text(
                              s.remote != null
                                  ? 'Itt szól: ${s.remote!.name}'
                                  : [if (view.artist != null) view.artist!, if (format.isNotEmpty) format].join(' · '),
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: VelaTypography.bodySm.copyWith(color: s.remote != null ? c.brandAmber : c.textSecondary),
                            ),
                          ],
                        ),
                      ),
                      if (s.remote != null)
                        const ConnectButton(size: 20)
                      else if (usb)
                        Tooltip(
                          message: 'Bit-perfect USB DAC',
                          child: Padding(
                            padding: const EdgeInsets.all(8),
                            child: VelaSvgIcon(VelaIcons.usb, size: 20, color: c.statusSuccessText),
                          ),
                        ),
                      IconButton(
                        tooltip: s.loading ? 'Töltés…' : (s.playing ? 'Szünet' : 'Lejátszás'),
                        onPressed: s.loading ? null : ref.read(playerProvider.notifier).togglePlay,
                        icon: s.loading
                            ? LoadingArc(size: 22, color: c.textPrimary)
                            : VelaSvgIcon(s.playing ? VelaIcons.pause : VelaIcons.play, size: 26, color: c.textPrimary),
                      ),
                      const SizedBox(width: 4),
                    ],
                  ),
                  Positioned(
                    left: 0,
                    right: 0,
                    top: 0,
                    child: Align(
                      alignment: Alignment.centerLeft,
                      child: FractionallySizedBox(
                        widthFactor: progress,
                        child: Container(height: 2, color: c.textPrimary),
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// „Nincs kapcsolat a szerverrel · Újrapróbálás 5 mp múlva · Most”.
class _OfflineBanner extends ConsumerStatefulWidget {
  const _OfflineBanner();

  @override
  ConsumerState<_OfflineBanner> createState() => _OfflineBannerState();
}

class _OfflineBannerState extends ConsumerState<_OfflineBanner> {
  Timer? _tick;

  @override
  void initState() {
    super.initState();
    _tick = Timer.periodic(const Duration(seconds: 1), (_) {
      if (!ref.read(connectionProvider).online && mounted) setState(() {});
    });
  }

  @override
  void dispose() {
    _tick?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final status = ref.watch(connectionProvider);
    if (status.online) return const SizedBox.shrink();
    final left = status.nextRetry?.difference(DateTime.now()).inSeconds;
    return SafeArea(
      bottom: false,
      child: Container(
        margin: const EdgeInsets.fromLTRB(12, 6, 12, 0),
        padding: const EdgeInsets.fromLTRB(14, 10, 6, 10),
        decoration: BoxDecoration(
          color: const Color(0xF2201418),
          borderRadius: BorderRadius.circular(14),
          border: Border.all(color: c.statusDanger.withValues(alpha: 0.45)),
        ),
        child: Row(
          children: [
            VelaSvgIcon(VelaIcons.wifiOff, size: 18, color: c.statusDanger),
            const SizedBox(width: 10),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    'Nincs kapcsolat a szerverrel',
                    style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary),
                  ),
                  if (left != null && left >= 0) Text('Újrapróbálás ${left + 1} mp múlva', style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
                ],
              ),
            ),
            TextButton(
              onPressed: () => ref.read(connectionProvider.notifier).check(),
              child: Text(
                'Most',
                style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary),
              ),
            ),
          ],
        ),
      ),
    );
  }
}
