/// Az Android-app közös elemei (B – Borítófény, mobilon): háttér, borító, sorok, lapok.
library;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import 'actions/track_sheet.dart';

/// A mobil oldalak oldalmargója.
const pageMargin = 22.0;

/// Az oldal háttere: a felső részen színes fényfoltok (a borító színéből, ha van).
class PageGlow extends StatelessWidget {
  const PageGlow({super.key, this.color, this.child});

  /// A fő szín; `null`: meleg borostyán (a kezdőlap színe).
  final Color? color;
  final Widget? child;

  @override
  Widget build(BuildContext context) {
    final main = color ?? const Color(0xFFB8742E);
    final hsl = HSLColor.fromColor(main);
    final deep = hsl.withLightness((hsl.lightness * 0.55).clamp(0.0, 1.0)).toColor();
    return Stack(fit: StackFit.expand, children: [
      GlowBackground(base: const Color(0xFF060609), spots: [
        GlowSpot(center: const Alignment(-1.1, -1.05), radius: 1.0, color: main.withValues(alpha: 0.55)),
        GlowSpot(center: const Alignment(0.9, -0.45), radius: 0.75, color: deep.withValues(alpha: 0.4)),
        const GlowSpot(center: Alignment(-1.0, 0.55), radius: 0.7, color: Color(0x591F4F8F)),
      ]),
      ?child,
    ]);
  }
}

/// Egy szerverborító adott méretben, kérésre a saját színével fénylő árnyékkal.
class Cover extends ConsumerWidget {
  const Cover(this.id, {super.key, required this.size, this.radius = 12, this.glow = false, this.round = false});
  final String? id;
  final double size;
  final double radius;
  final bool glow;
  final bool round;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final px = size > 200 ? 1024 : (size > 100 ? 512 : (size > 56 ? 256 : 128));
    final id = this.id;
    final image = ref.watch(coverImageProvider((id, px)));
    final color = glow && id != null ? ref.watch(serverCoverColorProvider(id)).value : null;
    final r = round ? size / 2 : radius;
    return Container(
      width: size,
      height: size,
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(r),
        boxShadow: glow
            ? [BoxShadow(color: (color ?? Colors.black).withValues(alpha: 0.7), blurRadius: size * 0.22, offset: Offset(0, size * 0.1), spreadRadius: -size * 0.05)]
            : null,
      ),
      child: CoverBox(image: image, size: size, radius: r),
    );
  }
}

/// Lejátszási lista borítója: a számai borítóiból mozaik (4, 8, 16 vagy 32 borító, a lista
/// méretétől függően; négynél kevesebbnél az első egészben).
class CoverMosaic extends ConsumerWidget {
  const CoverMosaic({super.key, required this.covers, required this.size, this.radius = 12});
  final List<String> covers;
  final double size;
  final double radius;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final (cols, rows) = mosaicGrid(covers.length, size);
    if (cols == 1) return Cover(covers.firstOrNull, size: size, radius: radius);
    final cw = size / cols, ch = size / rows;
    final cell = cw > ch ? cw : ch;
    return ClipRRect(
      borderRadius: BorderRadius.circular(radius),
      child: SizedBox(
        width: size,
        height: size,
        child: Wrap(children: [
          for (final c in covers.take(cols * rows))
            SizedBox(width: cw, height: ch, child: ClipRect(child: FittedBox(fit: BoxFit.cover, child: Cover(c, size: cell, radius: 0)))),
        ]),
      ),
    );
  }
}

/// A minőség címkéje egy albumon vagy számon (`24/96`, `DSD128`).
class QualityTag extends StatelessWidget {
  const QualityTag(this.f, {super.key, this.full = false});
  final AudioFormat f;

  /// A kodekkel együtt (`FLAC · 24/96`).
  final bool full;

  @override
  Widget build(BuildContext context) {
    final q = switch (f) {
      AlbumSummary(:final quality) || Track(:final quality) || AlbumVersion(:final quality) => quality,
      _ => Quality.cd,
    };
    final text = full && f.codecLabel != f.resolution ? '${f.codecLabel} · ${f.resolution}' : f.resolution;
    final mqa = switch (f) {
      AlbumSummary(:final mqa) || Track(:final mqa) || AlbumVersion(:final mqa) => mqa,
      _ => false,
    };
    final tag = FormatTag(text, tone: toneOfServer(q));
    return mqa ? Row(mainAxisSize: MainAxisSize.min, children: [tag, const SizedBox(width: 4), const MqaTag()]) : tag;
  }
}

/// Szakaszcím („Nemrég hozzáadva”), jobbra opcionális „Összes” hivatkozással.
class SectionTitle extends StatelessWidget {
  const SectionTitle(this.text, {super.key, this.onAll, this.padding = const EdgeInsets.fromLTRB(pageMargin, 26, pageMargin, 12)});
  final String text;
  final VoidCallback? onAll;
  final EdgeInsets padding;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Padding(
      padding: padding,
      child: Row(crossAxisAlignment: CrossAxisAlignment.end, children: [
        Expanded(child: Text(text, style: VelaTypography.title.copyWith(fontSize: 20, color: c.textPrimary))),
        if (onAll != null)
          GestureDetector(
            onTap: onAll,
            child: Text('Összes',
                style: VelaTypography.bodySm.copyWith(color: c.actionAccentText, decoration: TextDecoration.underline, decorationColor: c.actionAccentText)),
          ),
      ]),
    );
  }
}

/// Kis szürke nagybetűs felirat egy lista fölött („MOST SZÓL”, „KÖVETKEZIK · 5 SZÁM”).
class SmallCaps extends StatelessWidget {
  const SmallCaps(this.text, {super.key, this.padding = const EdgeInsets.fromLTRB(pageMargin, 18, pageMargin, 8)});
  final String text;
  final EdgeInsets padding;

  @override
  Widget build(BuildContext context) =>
      Padding(padding: padding, child: Text(text.toUpperCase(), style: VelaTypography.labelCaps.copyWith(color: context.vela.textMuted)));
}

/// A szerver száma szól-e most (a sorokon a kiemeléshez).
final playingTrackIdProvider = Provider<(int?, bool)>((ref) {
  final s = ref.watch(playerProvider);
  return (s.current?.track?.id, s.playing);
});

/// Egy szám sora (mobilon): borító vagy sorszám, cím, alatta előadó, minőség, „⋯”. Koppintás:
/// lejátszás, hosszú nyomás vagy „⋯”: műveletek.
class TrackTile extends ConsumerWidget {
  const TrackTile({
    super.key,
    required this.track,
    required this.onPlay,
    this.number,
    this.subtitle,
    this.showBadge = true,
    this.from,
    this.onRemove,
    this.removeLabel = 'Eltávolítás',
    this.trailing,
  });

  final Track track;
  final VoidCallback onPlay;

  /// Sorszám a borító helyett (albumoldal).
  final int? number;
  final String? subtitle;
  final bool showBadge;
  final PlayingFrom? from;
  final VoidCallback? onRemove;
  final String removeLabel;
  final Widget? trailing;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final t = track;
    final (playingId, playing) = ref.watch(playingTrackIdProvider);
    final current = playingId == t.id;
    void menu() => showTrackSheet(context, ref, TrackTarget.track(t, from: from, remove: onRemove, removeLabel: removeLabel));
    return Semantics(
      button: true,
      label: '${t.title}, ${t.shownArtist}${current ? ', most szól' : ''}',
      child: InkWell(
        onTap: onPlay,
        onLongPress: menu,
        child: Container(
          height: 64,
          padding: const EdgeInsets.symmetric(horizontal: pageMargin - 4),
          color: current ? const Color(0x14FFFFFF) : null,
          child: Row(children: [
            if (number != null)
              SizedBox(
                width: 30,
                child: current
                    ? Align(alignment: Alignment.centerLeft, child: PlayingBars(playing: playing))
                    : Text('$number', style: VelaTypography.mono.copyWith(fontSize: 13, color: c.textMuted)),
              )
            else ...[
              Cover(t.cover, size: 48, radius: 8),
              const SizedBox(width: 14),
            ],
            Expanded(
              child: Column(mainAxisAlignment: MainAxisAlignment.center, crossAxisAlignment: CrossAxisAlignment.start, children: [
                Row(children: [
                  Flexible(
                    child: Text(t.title,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: VelaTypography.bodyLg.copyWith(fontSize: 15, fontWeight: FontWeight.w500, color: current ? c.actionAccentText : c.textPrimary)),
                  ),
                  if (t.explicit) ...[const SizedBox(width: 6), const ExplicitMark(size: 14)],
                ]),
                const SizedBox(height: 2),
                Text(subtitle ?? '${t.shownArtist} · ${t.albumTitle}',
                    maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
              ]),
            ),
            if (showBadge) ...[const SizedBox(width: 10), QualityTag(t)],
            trailing ??
                IconButton(
                  onPressed: menu,
                  tooltip: 'Műveletek',
                  icon: VelaSvgIcon(VelaIcons.more, size: 20, color: c.textMuted),
                ),
          ]),
        ),
      ),
    );
  }
}

/// Lekerekített teljes szélességű gomb (fehér: elsődleges, üveg: másodlagos).
class PillButton extends StatelessWidget {
  const PillButton({super.key, required this.label, this.icon, this.onPressed, this.primary = true, this.busy = false});
  final String label;
  final VelaIcons? icon;
  final VoidCallback? onPressed;
  final bool primary;
  final bool busy;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final fg = primary ? const Color(0xFF0A0A0C) : c.textPrimary;
    return Material(
      color: primary ? c.textPrimary : const Color(0x1AFFFFFF),
      shape: StadiumBorder(side: primary ? BorderSide.none : const BorderSide(color: Color(0x24FFFFFF))),
      child: InkWell(
        customBorder: const StadiumBorder(),
        onTap: busy ? null : onPressed,
        child: SizedBox(
          height: 52,
          child: Row(mainAxisAlignment: MainAxisAlignment.center, children: [
            if (busy)
              SizedBox(width: 18, height: 18, child: CircularProgressIndicator(strokeWidth: 2, color: fg))
            else if (icon != null)
              VelaSvgIcon(icon!, size: 18, color: fg),
            if (busy || icon != null) const SizedBox(width: 10),
            Flexible(
              child: Text(label, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodyLg.copyWith(fontWeight: FontWeight.w600, color: fg)),
            ),
          ]),
        ),
      ),
    );
  }
}

/// Lejátszás és Keverés gomb egymás mellett (album, előadó, lista).
class PlayShuffleButtons extends StatelessWidget {
  const PlayShuffleButtons({super.key, required this.onPlay, required this.onShuffle});
  final VoidCallback? onPlay;
  final VoidCallback? onShuffle;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.fromLTRB(pageMargin, 16, pageMargin, 4),
        child: Row(children: [
          Expanded(child: PillButton(label: 'Lejátszás', icon: VelaIcons.play, onPressed: onPlay)),
          const SizedBox(width: 12),
          Expanded(child: PillButton(label: 'Keverés', icon: VelaIcons.shuffle, onPressed: onShuffle, primary: false)),
        ]),
      );
}

/// A felső sor: vissza nyíl, jobbra műveletek.
class BackRow extends StatelessWidget {
  const BackRow({super.key, this.actions = const []});
  final List<Widget> actions;

  @override
  Widget build(BuildContext context) => SizedBox(
        height: 52,
        child: Row(children: [
          const SizedBox(width: 6),
          IconButton(
            onPressed: () => Navigator.of(context).maybePop(),
            tooltip: 'Vissza',
            icon: VelaSvgIcon(VelaIcons.chevronLeft, size: 26, color: context.vela.textPrimary),
          ),
          const Spacer(),
          ...actions,
          const SizedBox(width: 6),
        ]),
      );
}

/// Ikongomb a felső sorokban.
class TopIcon extends StatelessWidget {
  const TopIcon(this.icon, {super.key, required this.tooltip, this.onPressed, this.color});
  final VelaIcons icon;
  final String tooltip;
  final VoidCallback? onPressed;
  final Color? color;

  @override
  Widget build(BuildContext context) => IconButton(
        onPressed: onPressed,
        tooltip: tooltip,
        icon: VelaSvgIcon(icon, size: 22, color: color ?? context.vela.textPrimary),
      );
}

/// Hiba a betöltéskor, újrapróbálással.
class LoadError extends StatelessWidget {
  const LoadError({super.key, required this.error, required this.onRetry});
  final Object error;
  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final network = error is ApiException && (error as ApiException).isNetwork;
    return Center(
      child: Padding(
        padding: const EdgeInsets.all(36),
        child: Column(mainAxisSize: MainAxisSize.min, children: [
          VelaSvgIcon(network ? VelaIcons.wifiOff : VelaIcons.warning, size: 36, color: c.textMuted),
          const SizedBox(height: VelaSpace.s4),
          Text(network ? 'A szerver nem érhető el.' : 'Nem sikerült betölteni.', style: VelaTypography.titleSm.copyWith(color: c.textPrimary)),
          const SizedBox(height: VelaSpace.s1),
          Text(error is ApiException ? (error as ApiException).message : '$error',
              textAlign: TextAlign.center, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
          const SizedBox(height: VelaSpace.s4),
          OutlinedButton(
            onPressed: onRetry,
            style: OutlinedButton.styleFrom(foregroundColor: c.textPrimary, side: BorderSide(color: c.borderDefault), shape: const StadiumBorder()),
            child: const Text('Újra'),
          ),
        ]),
      ),
    );
  }
}

/// Betöltés közben.
class Loading extends StatelessWidget {
  const Loading({super.key});

  @override
  Widget build(BuildContext context) => const Center(
        child: Padding(padding: EdgeInsets.all(40), child: SizedBox(width: 26, height: 26, child: CircularProgressIndicator(strokeWidth: 2))),
      );
}

/// Alsó lap a B-kinézetben: sötét, lekerekített, fogantyúval.
Future<T?> showVelaSheet<T>(BuildContext context, {required WidgetBuilder builder, bool scrollable = false}) => showModalBottomSheet<T>(
      context: context,
      useRootNavigator: true,
      isScrollControlled: true,
      backgroundColor: const Color(0xFF141418),
      barrierColor: const Color(0x99000000),
      shape: const RoundedRectangleBorder(borderRadius: BorderRadius.vertical(top: Radius.circular(26))),
      builder: (context) => SafeArea(
        top: false,
        child: Column(mainAxisSize: MainAxisSize.min, children: [
          Container(
            width: 40,
            height: 4,
            margin: const EdgeInsets.only(top: 10, bottom: 14),
            decoration: BoxDecoration(color: context.vela.textDisabled, borderRadius: BorderRadius.circular(2)),
          ),
          Flexible(child: builder(context)),
        ]),
      ),
    );

/// Egy sor egy alsó lapon (ikon, szöveg).
class SheetItem extends StatelessWidget {
  const SheetItem({super.key, required this.icon, required this.label, required this.onTap, this.color});
  final VelaIcons icon;
  final String label;
  final VoidCallback onTap;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return InkWell(
      onTap: onTap,
      child: SizedBox(
        height: 54,
        child: Row(children: [
          const SizedBox(width: pageMargin),
          VelaSvgIcon(icon, size: 21, color: color ?? c.textSecondary),
          const SizedBox(width: 18),
          Expanded(child: Text(label, style: VelaTypography.bodyLg.copyWith(color: color ?? c.textPrimary))),
        ]),
      ),
    );
  }
}

/// A görgethető oldalak alján kihagyott hely: a mini lejátszó és a menüsor ráúszik a tartalomra
/// (a keret `extendBody`-ja miatt az alsó padding már tartalmazza a magasságukat).
double bottomGap(BuildContext context) => MediaQuery.paddingOf(context).bottom + 20;

class BottomGap extends StatelessWidget {
  const BottomGap({super.key});

  @override
  Widget build(BuildContext context) => SizedBox(height: bottomGap(context));
}

/// Napszak szerinti köszönés.
String greeting(DateTime now) => switch (now.hour) {
      < 5 => 'Jó éjszakát',
      < 10 => 'Jó reggelt',
      < 18 => 'Szép napot',
      _ => 'Jó estét',
    };

/// Időtartam szövegesen: „52 perc”, „1 óra 24 perc”.
String longDuration(int ms) {
  if (ms < 60000) return '${(ms / 1000).round()} mp';
  final m = (ms / 60000).round();
  if (m < 60) return '$m perc';
  return m % 60 == 0 ? '${m ~/ 60} óra' : '${m ~/ 60} óra ${m % 60} perc';
}

/// Hibaüzenet a szigetre. A tárolót kapja (nem `ref`-et), mert gyakran egy már bezárt lap vagy
/// oldal után fut.
void showErrorIn(ProviderContainer container, String text, Object e) =>
    container.read(toastProvider.notifier).show(text, detail: e is ApiException ? e.message : '$e', tone: ToastTone.error);
