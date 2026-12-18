import 'dart:math' as math;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:url_launcher/url_launcher.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../now_playing/empty_state.dart' show PillButton;
import '../shell/nav.dart';
import 'discover_page.dart' show MixCard;
import 'videos_page.dart' show VideoCard;
import 'widgets.dart';

/// Az album összes számának lejátszása (a [start]-adiktól).
Future<void> playAlbum(WidgetRef ref, int albumId, {int start = 0, bool shuffle = false}) async {
  try {
    final detail = await ref.read(albumDetailProvider((albumId, null)).future);
    ref.read(playerProvider.notifier).playTracks(detail.tracks, start: start, from: PlayingFrom(detail.album.title, 'album', albumId: albumId), shuffle: shuffle);
  } catch (e) {
    ref.read(toastProvider.notifier).show('Az album nem játszható', detail: '$e', tone: ToastTone.error);
  }
}

/// A szűrőnek megfelelő albumok.
List<AlbumSummary> _filtered(List<AlbumSummary> list, Quality? q) =>
    q == null ? list : list.where((a) => q == Quality.mqa ? a.mqa : a.quality == q).toList();

/// Kezdőlap: Folytasd, a neked összeállított mixek, Nemrég hozzáadva, Nemrég játszott, Videók;
/// a minőségszűrők az albumsorokra hatnak.
class HomePage extends ConsumerStatefulWidget {
  const HomePage({super.key});

  @override
  ConsumerState<HomePage> createState() => _HomePageState();
}

class _HomePageState extends ConsumerState<HomePage> {
  Quality? _quality;

  @override
  Widget build(BuildContext context) {
    final home = ref.watch(homeProvider);
    final nav = ref.read(navProvider.notifier);
    return switch (home) {
      AsyncValue(:final value?) => _content(value, nav),
      AsyncError(:final error) => LoadError(error: error, onRetry: () => ref.invalidate(homeProvider)),
      _ => const _HomeSkeleton(),
    };
  }

  Widget _content(Home home, NavController nav) {
    final empty = home.continueListening == null && home.recentlyAdded.isEmpty && home.recentlyPlayed.isEmpty;
    if (empty) return const _EmptyLibrary();
    final added = _filtered(home.recentlyAdded, _quality);
    final played = _filtered(home.recentlyPlayed, _quality);
    final discover = ref.watch(discoverProvider).value;
    final mixes = discover?.mixes ?? const <MixSummary>[];
    final videos = ref.watch(videosProvider).value ?? const <Video>[];
    void open(AlbumSummary a) => nav.go(AlbumDest(a.id));
    void play(AlbumSummary a) => playAlbum(ref, a.id);
    return ListView(
      padding: const EdgeInsets.only(bottom: VelaSpace.s8),
      children: [
        if (home.continueListening != null) ...[_ContinueHero(c: home.continueListening!), const SizedBox(height: VelaSpace.s8)],
        FilterChips<Quality?>(options: qualityFilters, selected: _quality, onSelected: (q) => setState(() => _quality = q)),
        const SizedBox(height: VelaSpace.s8),
        if (mixes.isNotEmpty) ...[
          SectionHeader('Neked összeállított mixek', onAll: () => nav.go(const DiscoverDest())),
          _OneRow(itemWidth: 180, count: mixes.length, builder: (i, _) => MixCard(mix: mixes[i])),
          const SizedBox(height: VelaSpace.s10),
        ],
        SectionHeader('Nemrég hozzáadva', onAll: () => nav.go(const AlbumsDest())),
        if (added.isEmpty) const _NoneForFilter() else AlbumRow(albums: added, onOpen: open, onPlay: play),
        if (home.recentlyPlayed.isNotEmpty) ...[
          const SizedBox(height: VelaSpace.s10),
          const SectionHeader('Nemrég játszott'),
          if (played.isEmpty) const _NoneForFilter() else AlbumRow(albums: played, onOpen: open, onPlay: play),
        ],
        if (videos.isNotEmpty) ...[
          const SizedBox(height: VelaSpace.s10),
          SectionHeader('Videók neked', onAll: () => nav.go(const VideosDest())),
          _OneRow(itemWidth: 260, count: videos.length, builder: (i, w) => VideoCard(video: videos[i], width: w)),
        ],
        if (discover case Discover(becauseAlbum: final AlbumSummary album, :final because) when because.isNotEmpty) ...[
          const SizedBox(height: VelaSpace.s10),
          SectionHeader('Mert ezt hallgattad: ${album.title}', onAll: () => nav.go(const DiscoverDest())),
          AlbumRow(albums: because, onOpen: open, onPlay: play),
        ],
      ],
    );
  }
}

/// Egy sornyi kártya: annyi fér ki, ahány a szélességbe ([itemWidth] körüli méretben).
class _OneRow extends StatelessWidget {
  const _OneRow({required this.itemWidth, required this.count, required this.builder});
  final double itemWidth;
  final int count;
  final Widget Function(int index, double width) builder;

  @override
  Widget build(BuildContext context) => LayoutBuilder(builder: (context, box) {
        // A kártyák szélessége a sor szélességéből jön (mint az albumsorban), nem a darabszámból:
        // kevés elemnél sem nőnek óriásira.
        const gap = VelaSpace.s5;
        final n = math.max(2, ((box.maxWidth + gap) / (itemWidth + gap)).floor());
        final w = (box.maxWidth - gap * (n - 1)) / n;
        return Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          for (var i = 0; i < math.min(n, count); i++) ...[if (i > 0) const SizedBox(width: gap), SizedBox(width: w, child: builder(i, w))],
        ]);
      });
}

class _NoneForFilter extends StatelessWidget {
  const _NoneForFilter();

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.symmetric(vertical: VelaSpace.s4),
        child: Text('Ebben a minőségben nincs itt album.', style: VelaTypography.bodySm.copyWith(color: context.vela.textSecondary)),
      );
}

/// „Folytasd · 4. szám”: nagy borító, cím, előadó · év · számok, formátum, gombok.
class _ContinueHero extends ConsumerWidget {
  const _ContinueHero({required this.c});
  final ContinueListening c;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final col = context.vela;
    final a = c.album;
    final nav = ref.read(navProvider.notifier);
    return LayoutBuilder(builder: (context, box) {
      final coverSize = box.maxWidth >= 900 ? 220.0 : 160.0;
      return Row(
        crossAxisAlignment: CrossAxisAlignment.center,
        children: [
          CoverBox(image: ref.watch(coverImageProvider((a.cover, 512))), size: coverSize, radius: VelaRadius.card, shadow: true),
          const SizedBox(width: VelaSpace.s8),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text('FOLYTASD · ${c.position}. SZÁM', style: VelaTypography.labelCaps.copyWith(color: col.textSecondary)),
                const SizedBox(height: VelaSpace.s2),
                Text(a.title, maxLines: 2, overflow: TextOverflow.ellipsis, style: VelaTypography.hero.copyWith(color: col.textPrimary, fontSize: box.maxWidth >= 900 ? 56 : 40)),
                const SizedBox(height: VelaSpace.s2),
                Text(
                  [a.artist.name, if (a.year != null) '${a.year}', '${a.trackCount} szám'].join(' · '),
                  style: VelaTypography.titleSm.copyWith(fontWeight: FontWeight.w400, color: const Color(0xFFD4D4D8)),
                ),
                const SizedBox(height: VelaSpace.s3),
                Wrap(spacing: VelaSpace.s2, children: [
                  FormatTag(formatTagText(a), tone: toneOfServer(a.quality)),
                  FormatTag(a.channels == 2 ? 'Sztereó' : a.channels == 1 ? 'Monó' : '${a.channels} csatorna'),
                  if (a.mqa) const MqaTag(),
                ]),
                const SizedBox(height: VelaSpace.s5),
                Wrap(spacing: VelaSpace.s3, runSpacing: VelaSpace.s3, children: [
                  PillButton(label: 'Folytatás', icon: VelaIcons.play, primary: true, onPressed: () => playAlbum(ref, a.id, start: c.position - 1)),
                  PillButton(label: 'Album megnyitása', onPressed: () => nav.go(AlbumDest(a.id))),
                ]),
              ],
            ),
          ),
        ],
      );
    });
  }
}

class _EmptyLibrary extends ConsumerWidget {
  const _EmptyLibrary();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final s = ref.watch(sessionProvider).value;
    final admin = s is LoggedIn && s.user.role == Role.admin;
    return EmptyNote(
      title: 'A zenetár még üres',
      text: admin
          ? 'A szerver még nem olvasott be zenét. Zenemappát a webes adminban adhatsz hozzá.'
          : 'A szerver még nem olvasott be zenét. Szólj a szerver adminisztrátorának.',
      action: admin
          ? PillButton(
              label: 'Webes admin megnyitása',
              primary: true,
              onPressed: () => launchUrl(s.client.baseUrl.replace(path: '/'), mode: LaunchMode.externalApplication),
            )
          : null,
    );
  }
}

class _HomeSkeleton extends StatelessWidget {
  const _HomeSkeleton();

  @override
  Widget build(BuildContext context) => Shimmer(
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          const Row(children: [
            SkeletonBox(width: 220, height: 220, radius: 12),
            SizedBox(width: 32),
            Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              SkeletonBox(width: 120, height: 12),
              SizedBox(height: 16),
              SkeletonBox(width: 380, height: 48),
              SizedBox(height: 16),
              SkeletonBox(width: 240, height: 16),
            ]),
          ]),
          const SizedBox(height: 48),
          Row(children: [
            for (var i = 0; i < 5; i++) ...[
              if (i > 0) const SizedBox(width: 20),
              const Expanded(child: AspectRatio(aspectRatio: 1, child: SkeletonBox(radius: 12))),
            ],
          ]),
        ]),
      );
}
