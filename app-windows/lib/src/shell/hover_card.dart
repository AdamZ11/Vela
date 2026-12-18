import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../library/discover_page.dart' show startRadio;
import 'nav.dart';

/// Név a lejátszósávon (előadó vagy album): rámutatva aláhúzódik, kb. 0,4 mp múlva fölötte
/// kártya nyílik, amíg az egér a néven vagy a kártyán van; kattintásra az oldalára visz.
class HoverLink extends ConsumerStatefulWidget {
  const HoverLink({super.key, required this.text, required this.style, required this.card, required this.onTap});
  final String text;
  final TextStyle style;
  final Widget Function() card;
  final VoidCallback onTap;

  @override
  ConsumerState<HoverLink> createState() => _HoverLinkState();
}

class _HoverLinkState extends ConsumerState<HoverLink> {
  final _portal = OverlayPortalController(debugLabel: 'kártya');
  final _link = LayerLink();
  Timer? _timer;
  bool _overText = false;
  bool _overCard = false;

  static const showDelay = Duration(milliseconds: 400);
  static const hideDelay = Duration(milliseconds: 150);

  void _enterText() {
    setState(() => _overText = true);
    _timer?.cancel();
    if (!_portal.isShowing) _timer = Timer(showDelay, () => mounted ? _portal.show() : null);
  }

  void _leave() {
    _timer?.cancel();
    _timer = Timer(hideDelay, () {
      if (!mounted || _overText || _overCard) return;
      _portal.hide();
      setState(() {});
    });
  }

  void _tap() {
    _timer?.cancel();
    if (_portal.isShowing) _portal.hide();
    widget.onTap();
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return CompositedTransformTarget(
      link: _link,
      child: OverlayPortal(
        controller: _portal,
        overlayChildBuilder: (context) => CompositedTransformFollower(
          link: _link,
          targetAnchor: Alignment.topLeft,
          followerAnchor: Alignment.bottomLeft,
          offset: const Offset(-12, -14),
          child: Align(
            alignment: Alignment.bottomLeft,
            child: MouseRegion(
              onEnter: (_) => _overCard = true,
              onExit: (_) {
                _overCard = false;
                _leave();
              },
              child: TapRegion(onTapInside: (_) {}, child: widget.card()),
            ),
          ),
        ),
        child: MouseRegion(
          cursor: SystemMouseCursors.click,
          onEnter: (_) => _enterText(),
          onExit: (_) {
            setState(() => _overText = false);
            _leave();
          },
          child: GestureDetector(
            onTap: _tap,
            child: Text(
              widget.text,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: _overText || _portal.isShowing
                  ? widget.style.copyWith(color: context.vela.textPrimary, decoration: TextDecoration.underline, decorationColor: context.vela.textPrimary)
                  : widget.style,
            ),
          ),
        ),
      ),
    );
  }
}

void _go(WidgetRef ref, Dest d) {
  ref.read(nowPlayingOpenProvider.notifier).close();
  ref.read(navProvider.notifier).go(d);
}

/// A kártya kerete: felül a kép (rajta a felirat), alatta a tartalom.
class _Card extends ConsumerWidget {
  const _Card({required this.cover, required this.kicker, required this.title, required this.children, this.alignment = Alignment.center});
  final String? cover;

  /// A kép kivágása: a borító középről, a (többnyire álló) Wikipédia-fotó felülről.
  final Alignment alignment;
  final String kicker;
  final String title;
  final List<Widget> children;

  static const width = 340.0;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    return Material(
      type: MaterialType.transparency,
      child: Container(
        width: width,
        decoration: BoxDecoration(
          color: const Color(0xF518161C),
          borderRadius: BorderRadius.circular(16),
          border: Border.all(color: const Color(0x1FFFFFFF)),
          boxShadow: const [BoxShadow(color: Color(0xA6000000), blurRadius: 70, offset: Offset(0, 30))],
        ),
        clipBehavior: Clip.antiAlias,
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
          SizedBox(
            height: 160,
            child: Stack(fit: StackFit.expand, children: [
              if (ref.watch(coverImageProvider((cover, 512))) case final img?)
                Image(image: img, fit: BoxFit.cover, alignment: alignment, errorBuilder: (_, _, _) => const ColoredBox(color: Color(0xFF2A2F3A)))
              else
                const ColoredBox(color: Color(0xFF2A2F3A)),
              const DecoratedBox(
                decoration: BoxDecoration(
                  gradient: LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [Color(0x00000000), Color(0xD9000000)], stops: [0.35, 1]),
                ),
              ),
              Positioned(
                left: 16,
                right: 16,
                bottom: 12,
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Text(kicker.toUpperCase(), style: VelaTypography.labelCaps.copyWith(color: const Color(0xFFD4D4D8))),
                  Text(title, maxLines: 2, overflow: TextOverflow.ellipsis, style: VelaTypography.h2.copyWith(fontSize: 22, color: c.textPrimary)),
                ]),
              ),
            ]),
          ),
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 12, 16, 14),
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: children),
          ),
        ]),
      ),
    );
  }
}

Widget _facts(BuildContext context, List<Widget> items) => Wrap(spacing: 6, runSpacing: 6, children: items);

Widget _fact(BuildContext context, String text) => Container(
      padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 2),
      decoration: BoxDecoration(color: const Color(0x0FFFFFFF), borderRadius: BorderRadius.circular(999)),
      child: Text(text, style: VelaTypography.meta.copyWith(color: context.vela.textSecondary)),
    );

Widget _button(BuildContext context, String label, VoidCallback onPressed, {bool primary = false}) {
  final c = context.vela;
  return Padding(
    padding: const EdgeInsets.only(right: 8),
    child: TextButton(
      onPressed: onPressed,
      style: TextButton.styleFrom(
        backgroundColor: primary ? c.textPrimary : Colors.transparent,
        foregroundColor: primary ? const Color(0xFF0A0A0C) : c.textPrimary,
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
        minimumSize: const Size(0, 30),
        shape: StadiumBorder(side: primary ? BorderSide.none : const BorderSide(color: Color(0x2EFFFFFF))),
        textStyle: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w600),
      ),
      child: Text(label),
    ),
  );
}

/// Előadókártya: a saját zenetár adatai (albumok, számok, műfaj, évek), és ha a szerveren be van
/// kapcsolva, az internetről letöltött adatok: a Wikipédia-cikk képe és rövid leírása
/// forrásmegjelöléssel, ország, alakulás éve. Ha nincsenek, a kép az első album borítója.
class ArtistHoverCard extends ConsumerWidget {
  const ArtistHoverCard({super.key, required this.artistId, required this.name});
  final int artistId;
  final String name;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final d = ref.watch(artistDetailProvider(artistId)).value;
    final info = ref.watch(artistInfoProvider(artistId)).value;
    final albums = d?.albums ?? const <AlbumSummary>[];
    final cover = coverOf(d, info);
    final genre = info?.genres.firstOrNull ?? albums.map((a) => a.genre).whereType<String>().firstOrNull;
    final country = info == null ? null : countryName(info);
    final founded = info == null ? null : _founded(info);
    // Ha tudjuk az alakulás évét, az albumok évei helyett az látszik.
    final span = founded == null ? _span(albums) : null;
    return _Card(
        cover: cover,
        alignment: info?.image != null && cover == info?.image ? const Alignment(0, -0.6) : Alignment.center,
        kicker: 'Előadó',
        title: d?.artist.name ?? name,
        children: [
      if (d == null)
        Text('Betöltés…', style: VelaTypography.bodySm.copyWith(color: c.textMuted))
      else ...[
        _facts(context, [
          if (country != null) _fact(context, country),
          if (founded != null) _fact(context, founded),
          _fact(context, '${d.artist.albumCount} album'),
          _fact(context, '${d.artist.trackCount} szám'),
          if (genre != null) _fact(context, genre),
          if (span != null) _fact(context, span),
        ]),
        if (info?.description case final text?) ...[
          const SizedBox(height: 10),
          Text(text, maxLines: 6, overflow: TextOverflow.ellipsis, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
          if (info!.attribution case final source?) ...[
            const SizedBox(height: 4),
            Text(source, style: VelaTypography.caption.copyWith(color: c.textMuted)),
          ],
        ],
        if (albums.isNotEmpty) ...[
          const SizedBox(height: 12),
          Text('ALBUMOK A ZENETÁRBAN', style: VelaTypography.labelCaps.copyWith(color: c.textMuted)),
          const SizedBox(height: 6),
          Row(children: [
            for (final a in albums.take(4))
              Padding(
                padding: const EdgeInsets.only(right: 8),
                child: Tooltip(
                  message: a.title,
                  child: GestureDetector(
                    onTap: () => _go(ref, AlbumDest(a.id)),
                    child: MouseRegion(cursor: SystemMouseCursors.click, child: CoverBox(image: ref.watch(coverImageProvider((a.cover, 128))), size: 64, radius: 6)),
                  ),
                ),
              ),
          ]),
        ],
      ],
      const SizedBox(height: 12),
      Wrap(runSpacing: 6, children: [
        _button(context, 'Ugrás az előadóhoz', () => _go(ref, ArtistDest(artistId)), primary: true),
        _button(context, 'Rádió', () {
          ref.read(nowPlayingOpenProvider.notifier).close();
          unawaited(startRadio(ref, artistId: artistId, name: d?.artist.name ?? name));
        }),
      ]),
    ]);
  }

  /// A kártya képe: a Wikipédia-cikk képe, ha van, különben az előadó (első album) borítója.
  static String? coverOf(ArtistDetail? d, ArtistInfo? info) => info?.image ?? d?.artist.cover ?? d?.albums.firstOrNull?.cover;

  /// „alakult 1970”, „1998–2015”, személynél „sz. 1990”.
  static String? _founded(ArtistInfo info) {
    final (from, to) = (info.beginYear, info.endYear);
    if (from == null) return null;
    if (to != null) return '$from–$to';
    return info.kind == 'person' ? 'sz. $from' : 'alakult $from';
  }

  static String? _span(List<AlbumSummary> albums) {
    final years = albums.map((a) => a.year).whereType<int>().toList()..sort();
    if (years.isEmpty) return null;
    return years.first == years.last ? '${years.first}' : '${years.first}–${years.last}';
  }
}

/// Albumkártya: borító, év, előadó, számok, hossz, minőség, a mostani szám és a szomszédai.
class AlbumHoverCard extends ConsumerWidget {
  const AlbumHoverCard({super.key, required this.albumId, required this.title, this.currentTrackId});
  final int albumId;
  final String title;
  final int? currentTrackId;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final d = ref.watch(albumDetailProvider((albumId, null))).value;
    final a = d?.album;
    final tracks = d?.tracks ?? const <Track>[];
    final i = tracks.indexWhere((t) => t.id == currentTrackId);
    final shown = i < 0 ? tracks.take(3).toList() : tracks.sublist((i - 1).clamp(0, tracks.length), (i + 2).clamp(0, tracks.length));
    return _Card(cover: a?.cover, kicker: a?.year == null ? 'Album' : 'Album · ${a!.year}', title: a?.title ?? title, children: [
      if (a == null)
        Text('Betöltés…', style: VelaTypography.bodySm.copyWith(color: c.textMuted))
      else ...[
        _facts(context, [
          _fact(context, a.artist.name),
          _fact(context, '${a.trackCount} szám'),
          _fact(context, '${(a.durationMs / 60000).round()} perc'),
          FormatTag(a.resolution, tone: toneOfServer(a.quality)),
        ]),
        const SizedBox(height: 10),
        for (final t in shown)
          Padding(
            padding: const EdgeInsets.symmetric(vertical: 3),
            child: Row(children: [
              SizedBox(
                width: 26,
                child: Text('${t.trackNo ?? ''}.', style: VelaTypography.mono.copyWith(fontSize: 12, color: t.id == currentTrackId ? c.brandAmber : c.textSecondary)),
              ),
              Expanded(
                child: Text(
                  t.id == currentTrackId ? '${t.title} · most szól' : t.title,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: VelaTypography.bodySm.copyWith(color: t.id == currentTrackId ? c.brandAmber : c.textPrimary),
                ),
              ),
              Text(formatDurationMs(t.durationMs), style: VelaTypography.mono.copyWith(fontSize: 12, color: c.textSecondary)),
            ]),
          ),
      ],
      const SizedBox(height: 12),
      Wrap(runSpacing: 6, children: [
        _button(context, 'Album megnyitása', () => _go(ref, AlbumDest(albumId)), primary: true),
        if (tracks.isNotEmpty)
          _button(context, 'Keverve', () {
            ref.read(playerProvider.notifier).playTracks(tracks, from: PlayingFrom(a!.title, 'album', albumId: albumId), shuffle: true);
          }),
      ]),
    ]);
  }
}

/// Az ország magyar neve az ISO-kódból; ismeretlen kódnál maga a kód, kód nélkül a terület
/// (angolul, ahogy a MusicBrainzen van).
String? countryName(ArtistInfo info) {
  final code = info.country;
  if (code == null) return info.area;
  return _countries[code] ?? code;
}

const _countries = {
  'HU': 'Magyarország', 'GB': 'Egyesült Királyság', 'US': 'Egyesült Államok', 'DE': 'Németország', 'FR': 'Franciaország',
  'IT': 'Olaszország', 'ES': 'Spanyolország', 'PT': 'Portugália', 'NL': 'Hollandia', 'BE': 'Belgium', 'AT': 'Ausztria',
  'CH': 'Svájc', 'SE': 'Svédország', 'NO': 'Norvégia', 'DK': 'Dánia', 'FI': 'Finnország', 'IS': 'Izland', 'IE': 'Írország',
  'PL': 'Lengyelország', 'CZ': 'Csehország', 'SK': 'Szlovákia', 'RO': 'Románia', 'RS': 'Szerbia', 'HR': 'Horvátország',
  'SI': 'Szlovénia', 'UA': 'Ukrajna', 'RU': 'Oroszország', 'GR': 'Görögország', 'TR': 'Törökország', 'IL': 'Izrael',
  'CA': 'Kanada', 'MX': 'Mexikó', 'BR': 'Brazília', 'AR': 'Argentína', 'CU': 'Kuba', 'JM': 'Jamaica', 'AU': 'Ausztrália',
  'NZ': 'Új-Zéland', 'JP': 'Japán', 'KR': 'Dél-Korea', 'CN': 'Kína', 'IN': 'India', 'ZA': 'Dél-afrikai Köztársaság',
  'NG': 'Nigéria', 'ML': 'Mali', 'SN': 'Szenegál', 'EG': 'Egyiptom', 'XW': 'Világ', 'XE': 'Európa',
};
