/// Kezdőlap: logó, kimenet és fiók; köszönés; „Folytasd” üvegkártya; a neked összeállított
/// mixek; „Nemrég hozzáadva” és „Nemrég játszott” sorok; a videók. A hangulat szerinti mix és a
/// többi javaslat a Felfedezés fülön van.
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
import '../videos/videos_page.dart' show VideoStrip, VideosPage;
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
            onRefresh: () {
              ref.invalidate(discoverProvider);
              return ref.refresh(homeProvider.future);
            },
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
                // Frissítés közben a régi tartalom marad (nem villan be a töltés).
                AsyncValue(:final value?) => _content(context, ref, value),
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
    final videos = ref.watch(videosProvider).value ?? const <Video>[];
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
      const SliverToBoxAdapter(child: DiscoverMixes(title: 'Neked összeállított mixek')),
      if (h.recentlyAdded.isNotEmpty) ...[
        SliverToBoxAdapter(
          child: SectionTitle('Nemrég hozzáadva', onAll: () {
            ref.read(albumPrefsProvider.notifier).setSort(AlbumSort.added);
            openLibrarySection(ref, LibraryTab.albums);
          }),
        ),
        SliverToBoxAdapter(child: AlbumStrip(albums: h.recentlyAdded)),
      ],
      if (h.recentlyPlayed.isNotEmpty) ...[
        const SliverToBoxAdapter(child: SectionTitle('Nemrég játszott')),
        SliverToBoxAdapter(child: AlbumStrip(albums: h.recentlyPlayed)),
      ],
      if (videos.isNotEmpty) ...[
        SliverToBoxAdapter(child: SectionTitle('Videók neked', onAll: () => openPage(ref, const VideosPage()))),
        SliverToBoxAdapter(child: VideoStrip(videos: videos.take(10).toList())),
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

/// Napi mixek, [moods]-zal a hangulat szerinti mix is (csak ha a szerver már elemzett).
class DiscoverMixes extends ConsumerWidget {
  const DiscoverMixes({super.key, this.title = 'Napi mixek', this.moods = false});
  final String title;
  final bool moods;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final d = ref.watch(discoverProvider).value;
    if (d == null || d.analyzed == 0) return const SizedBox.shrink();
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      if (d.mixes.isNotEmpty) ...[
        SectionTitle(title),
        SizedBox(
          height: 150 + 56,
          child: ListView.separated(
            scrollDirection: Axis.horizontal,
            padding: const EdgeInsets.symmetric(horizontal: pageMargin),
            itemCount: d.mixes.length,
            separatorBuilder: (_, _) => const SizedBox(width: 14),
            itemBuilder: (_, i) => MixCard(mix: d.mixes[i]),
          ),
        ),
      ],
      if (moods) ...[
        const SectionTitle('Hangulat szerint'),
        Padding(
          padding: const EdgeInsets.symmetric(horizontal: pageMargin),
          child: Wrap(spacing: 10, runSpacing: 10, children: [
            for (final m in const [Mood.calm, Mood.evening, Mood.focus, Mood.energy]) _MoodChip(mood: m),
          ]),
        ),
      ],
    ]);
  }
}

/// Egy napi mix kártyája (a hangulat színes borítója); koppintásra szól.
class MixCard extends ConsumerWidget {
  const MixCard({super.key, required this.mix});
  final MixSummary mix;

  Future<void> _play(WidgetRef ref) async {
    final container = ProviderScope.containerOf(ref.context, listen: false);
    try {
      final d = await container.read(apiProvider).dailyMix(mix.mood);
      container.read(playerProvider.notifier).playSuggestions(d.tracks, from: PlayingFrom('Napi mix: ${d.name}', 'mix'));
    } catch (e) {
      showErrorIn(container, 'A mix nem játszható', e);
    }
  }

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final a = mix.artists;
    final artists = switch (a.length) { 0 => '', 1 => a[0], 2 => '${a[0]} és ${a[1]}', _ => '${a[0]}, ${a[1]} és mások' };
    return Semantics(
      button: true,
      label: 'Napi mix: ${mix.name}. $artists',
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: () => _play(ref),
        child: SizedBox(
          width: 150,
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            if (mix.covers.isEmpty)
              SizedBox(width: 150, child: MixCover(art: MixArt.values[mix.mood.index], kicker: 'NAPI MIX', label: mix.name))
            else
              // Borítómozaik a mix első albumaiból, bal alul a mix neve a hangulat színével.
              Stack(children: [
                CoverMosaic(covers: [for (var i = 0; i < 4; i++) mix.covers[i % mix.covers.length]], size: 150),
                Positioned(
                  left: 8,
                  bottom: 8,
                  child: Container(
                    padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
                    decoration: BoxDecoration(color: MixArt.values[mix.mood.index].top, borderRadius: BorderRadius.circular(999)),
                    child: Text(mix.name, style: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w700, color: const Color(0xFF0A0A0C))),
                  ),
                ),
              ]),
            const SizedBox(height: 9),
            if (mix.covers.isNotEmpty)
              Text('Napi mix · ${mix.name}', maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
            Text(artists, maxLines: mix.covers.isEmpty ? 2 : 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
          ]),
        ),
      ),
    );
  }
}

/// Egy hangulat: koppintásra abból készül mix (tempókorlát nélkül).
class _MoodChip extends ConsumerWidget {
  const _MoodChip({required this.mood});
  final Mood mood;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final name = moodLabel(mood);
    final label = name.replaceRange(0, 1, name[0].toUpperCase());
    final art = MixArt.values[mood.index];
    return Semantics(
      button: true,
      label: 'Hangulat-mix: $label',
      child: GestureDetector(
        onTap: () async {
          final container = ProviderScope.containerOf(context, listen: false);
          try {
            final list = await container.read(apiProvider).moodMix(mood, limit: 40);
            if (list.isEmpty) {
              container.read(toastProvider.notifier).show('Nincs $name hangulatú dal');
            } else {
              container.read(playerProvider.notifier).playSuggestions(list, from: PlayingFrom('Hangulat-mix: $name', 'mix'));
            }
          } catch (e) {
            showErrorIn(container, 'A mix nem készült el', e);
          }
        },
        child: Container(
          height: 40,
          padding: const EdgeInsets.symmetric(horizontal: 16),
          decoration: BoxDecoration(
            color: const Color(0x14FFFFFF),
            borderRadius: BorderRadius.circular(VelaRadius.pill),
            border: Border.all(color: c.borderDefault),
          ),
          child: Row(mainAxisSize: MainAxisSize.min, children: [
            Container(width: 10, height: 10, decoration: BoxDecoration(shape: BoxShape.circle, gradient: LinearGradient(colors: [art.top, art.bottom]))),
            const SizedBox(width: 8),
            Text(label, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w500, color: c.textPrimary)),
          ]),
        ),
      ),
    );
  }
}

/// „Mert sokat hallgattad…” és ritkán hallgatott kincsek.
class DiscoverPicks extends ConsumerWidget {
  const DiscoverPicks({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final d = ref.watch(discoverProvider).value;
    if (d == null) return const SizedBox.shrink();
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      if (d.becauseAlbum != null && d.because.isNotEmpty) ...[
        SectionTitle('Mert sokat hallgattad: ${d.becauseAlbum!.title}'),
        AlbumStrip(albums: d.because),
      ],
      if (d.rare.isNotEmpty) ...[
        const SectionTitle('Ritkán hallgatott kincsek'),
        AlbumStrip(albums: d.rare),
      ],
    ]);
  }
}
