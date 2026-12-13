/// Kezdőlap: logó, kimenet és fiók; köszönés; „Folytasd” üvegkártya; „Nemrég hozzáadva” és
/// „Nemrég játszott” sorok.
library;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../library/album_grid.dart';
import '../library/album_page.dart';
import '../library/library_page.dart';
import '../now/signal_sheet.dart';
import '../settings/settings_page.dart';
import '../shell/nav.dart';
import '../widgets.dart';

class HomePage extends ConsumerWidget {
  const HomePage({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final async = ref.watch(homeProvider);
    final session = ref.watch(sessionProvider).value;
    final user = session is LoggedIn ? session.user : null;
    return Scaffold(
      backgroundColor: Colors.transparent,
      body: PageGlow(
        child: SafeArea(
          bottom: false,
          child: RefreshIndicator(
            onRefresh: () => ref.refresh(homeProvider.future),
            child: CustomScrollView(slivers: [
              SliverToBoxAdapter(
                child: Padding(
                  padding: const EdgeInsets.fromLTRB(pageMargin, 10, 12, 0),
                  child: Row(children: [
                    const VelaLogo(height: 26),
                    const Spacer(),
                    TopIcon(VelaIcons.speaker, tooltip: 'Kimenet és jelút', onPressed: () => showSignalSheet(context)),
                    const SizedBox(width: 2),
                    Semantics(
                      button: true,
                      label: 'Beállítások',
                      child: GestureDetector(
                        onTap: () => Navigator.of(context, rootNavigator: true).push(pageRoute(const SettingsPage())),
                        child: Container(
                          width: 34,
                          height: 34,
                          margin: const EdgeInsets.only(right: 6),
                          decoration: const BoxDecoration(
                            shape: BoxShape.circle,
                            gradient: LinearGradient(colors: [Color(0xFFF0C46A), Color(0xFFEC6F9B)]),
                          ),
                          alignment: Alignment.center,
                          child: Text(
                            (user?.shownName.characters.firstOrNull ?? '?').toUpperCase(),
                            style: VelaTypography.body.copyWith(fontWeight: FontWeight.w700, color: const Color(0xFF0A0A0C)),
                          ),
                        ),
                      ),
                    ),
                  ]),
                ),
              ),
              SliverToBoxAdapter(
                child: Padding(
                  padding: const EdgeInsets.fromLTRB(pageMargin, 22, pageMargin, 0),
                  child: Text(greeting(DateTime.now()), style: VelaTypography.h1.copyWith(fontSize: 30, color: c.textPrimary)),
                ),
              ),
              ...switch (async) {
                AsyncData(:final value) => _content(context, ref, value),
                AsyncError(:final error) => [
                    SliverFillRemaining(hasScrollBody: false, child: LoadError(error: error, onRetry: () => ref.invalidate(homeProvider))),
                  ],
                _ => [const SliverToBoxAdapter(child: Padding(padding: EdgeInsets.only(top: 80), child: Loading()))],
              },
              const SliverToBoxAdapter(child: BottomGap()),
            ]),
          ),
        ),
      ),
    );
  }

  List<Widget> _content(BuildContext context, WidgetRef ref, Home h) {
    if (h.recentlyAdded.isEmpty && h.continueListening == null) {
      return const [
        SliverToBoxAdapter(
          child: EmptyNote(
            title: 'A zenetár még üres',
            text: 'A szerver még nem olvasott be zenét. Zenemappát a webes adminban lehet hozzáadni.',
          ),
        ),
      ];
    }
    return [
      if (h.continueListening != null) SliverToBoxAdapter(child: _Continue(item: h.continueListening!)),
      if (h.recentlyAdded.isNotEmpty) ...[
        SliverToBoxAdapter(
          child: SectionTitle('Nemrég hozzáadva', onAll: () {
            ref.read(libraryTabProvider.notifier).set(LibraryTab.albums);
            ref.read(albumPrefsProvider.notifier).setSort(AlbumSort.added);
            ref.read(shellTabProvider.notifier).select(ShellTab.library);
          }),
        ),
        SliverToBoxAdapter(child: AlbumStrip(albums: h.recentlyAdded)),
      ],
      if (h.recentlyPlayed.isNotEmpty) ...[
        const SliverToBoxAdapter(child: SectionTitle('Nemrég játszott')),
        SliverToBoxAdapter(child: AlbumStrip(albums: h.recentlyPlayed)),
      ],
    ];
  }
}

/// „Folytasd”: az utoljára hallgatott album, onnan, ahol abbamaradt.
class _Continue extends ConsumerStatefulWidget {
  const _Continue({required this.item});
  final ContinueListening item;

  @override
  ConsumerState<_Continue> createState() => _ContinueState();
}

class _ContinueState extends ConsumerState<_Continue> {
  bool _busy = false;

  Future<void> _play() async {
    final x = widget.item;
    final container = ProviderScope.containerOf(context, listen: false);
    setState(() => _busy = true);
    try {
      final d = await ref.read(apiProvider).album(x.album.id);
      final i = d.tracks.indexWhere((t) => t.id == x.track.id);
      final player = ref.read(playerProvider.notifier);
      player.playTracks(d.tracks, start: i < 0 ? 0 : i, from: PlayingFrom(x.album.title, 'album', albumId: x.album.id));
      if (i >= 0 && x.position > 5000) player.seek(Duration(milliseconds: x.position));
    } catch (e) {
      showErrorIn(container, 'Nem indítható', e);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final x = widget.item;
    final total = x.track.durationMs ?? 0;
    final progress = total > 0 ? (x.position / total).clamp(0.0, 1.0) : 0.0;
    return Padding(
      padding: const EdgeInsets.fromLTRB(pageMargin, 20, pageMargin, 0),
      child: GestureDetector(
        onTap: () => openPage(ref, AlbumPage(id: x.album.id)),
        child: GlassPanel(
          radius: 20,
          padding: const EdgeInsets.all(14),
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text('FOLYTASD', style: VelaTypography.labelCaps.copyWith(color: c.textMuted)),
            const SizedBox(height: 10),
            Row(children: [
              Cover(x.album.cover, size: 64, radius: 10),
              const SizedBox(width: 14),
              Expanded(
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Text(x.track.title, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodyLg.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
                  const SizedBox(height: 2),
                  Text('${x.album.title} · ${x.album.artist.name}',
                      maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
                  const SizedBox(height: 10),
                  ClipRRect(
                    borderRadius: BorderRadius.circular(2),
                    child: LinearProgressIndicator(value: progress, minHeight: 3, color: c.textPrimary, backgroundColor: const Color(0x26FFFFFF)),
                  ),
                ]),
              ),
              const SizedBox(width: 12),
              _busy
                  ? const SizedBox(width: 48, height: 48, child: Padding(padding: EdgeInsets.all(13), child: CircularProgressIndicator(strokeWidth: 2)))
                  : VelaPlayButton(playing: false, size: 48, onPressed: _play),
            ]),
          ]),
        ),
      ),
    );
  }
}
