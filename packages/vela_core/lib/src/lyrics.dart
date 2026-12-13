import 'dart:math' as math;

import 'package:flutter/scheduler.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:vela_api/vela_api.dart' as api;
import 'package:vela_ui/vela_ui.dart';

import 'player_controller.dart';
import 'session.dart';
import 'settings.dart';

/// Egy szám dalszövege a szerverről; `null`, ha nincs.
final lyricsProvider = FutureProvider.autoDispose.family<api.Lyrics?, int>((ref, trackId) => ref.watch(apiProvider).lyrics(trackId));

/// A dalszöveg késleltetése számonként, ezredmásodpercben (pozitív: a szöveg később jön).
/// A készüléken marad meg.
final lyricsOffsetProvider = NotifierProvider.family<LyricsOffsetNotifier, int, int>(LyricsOffsetNotifier.new);

class LyricsOffsetNotifier extends Notifier<int> {
  LyricsOffsetNotifier(this.trackId);
  final int trackId;

  /// Egy lépés a „−0,5 s” / „+0,5 s” gombokon.
  static const step = 500;
  static const limit = 15000;

  String get _key => 'lyrics.offset.$trackId';

  @override
  int build() => ref.watch(preferencesProvider).getInt(_key) ?? 0;

  Future<void> nudge(int ms) async {
    state = (state + ms).clamp(-limit, limit);
    final prefs = ref.read(preferencesProvider);
    state == 0 ? await prefs.remove(_key) : await prefs.setInt(_key, state);
  }
}

/// A dalszöveg betűmérete (A− / A+) szorzóként.
final lyricsScaleProvider = NotifierProvider<LyricsScaleNotifier, double>(LyricsScaleNotifier.new);

class LyricsScaleNotifier extends Notifier<double> {
  static const steps = [0.8, 0.9, 1.0, 1.15, 1.3];
  static const _key = 'lyrics.scale';

  @override
  double build() {
    final v = ref.watch(preferencesProvider).getDouble(_key);
    return steps.contains(v) ? v! : 1.0;
  }

  bool get canGrow => state < steps.last;
  bool get canShrink => state > steps.first;

  Future<void> grow() => _set(steps.firstWhere((s) => s > state, orElse: () => steps.last));
  Future<void> shrink() => _set(steps.lastWhere((s) => s < state, orElse: () => steps.first));

  Future<void> _set(double v) async {
    state = v;
    await ref.read(preferencesProvider).setDouble(_key, v);
  }
}

/// Az időzített szöveg aktuális sora: az utolsó, ami [ms]-ig elkezdődött; −1 az első előtt.
int activeLyricLine(List<api.LyricLine> lines, int ms) {
  var lo = 0, hi = lines.length - 1, found = -1;
  while (lo <= hi) {
    final mid = (lo + hi) >> 1;
    if ((lines[mid].ms ?? 0) <= ms) {
      found = mid;
      lo = mid + 1;
    } else {
      hi = mid - 1;
    }
  }
  return found;
}

/// A szöveg forrása a fejlécben: „Szinkronizált · .lrc a mappából”.
String lyricsLabel(api.Lyrics l, {bool withSource = true}) {
  final kind = l.instrumental ? 'Instrumentális' : (l.synced ? 'Szinkronizált' : 'Nem szinkronizált');
  if (!withSource) return kind;
  final source = switch (l.source) {
    api.LyricsSource.file => '.lrc a mappából',
    api.LyricsSource.embedded => 'a fájl címkéjéből',
    api.LyricsSource.lrclib => 'LRCLIB',
  };
  return '$kind · $source';
}

/// A késleltetés kiírva: „+0,5 s”, „−1,0 s”, „0 s”.
String lyricsOffsetLabel(int ms) {
  if (ms == 0) return '0 s';
  final s = (ms.abs() / 1000).toStringAsFixed(1).replaceAll('.', ',');
  return '${ms > 0 ? '+' : '−'}$s s';
}

/// A dalszöveg betűi.
class LyricsStyle {
  const LyricsStyle({
    required this.size,
    required this.activeSize,
    this.weight = FontWeight.w600,
    this.activeWeight = FontWeight.w700,
    this.activeLetterSpacing = -0.6,
    this.gap = 18,
  });

  final double size;
  final double activeSize;
  final FontWeight weight;
  final FontWeight activeWeight;
  final double activeLetterSpacing;

  /// A sorok közti hely.
  final double gap;
}

/// A szám dalszövege. Időzítettnél az aktuális sor nagyobb és balról jobbra kitöltődik, a
/// többi a távolsággal halványul, és a nézet követi a lejátszást (kézi görgetés után pár
/// másodpercig nem). Egy sorra koppintva odaugrik a lejátszás.
class LyricsView extends ConsumerWidget {
  const LyricsView({super.key, required this.trackId, required this.style, this.align = TextAlign.left, this.padding = EdgeInsets.zero});

  final int trackId;
  final LyricsStyle style;
  final TextAlign align;
  final EdgeInsets padding;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final scale = ref.watch(lyricsScaleProvider);
    final scaled = LyricsStyle(
      size: style.size * scale,
      activeSize: style.activeSize * scale,
      weight: style.weight,
      activeWeight: style.activeWeight,
      activeLetterSpacing: style.activeLetterSpacing,
      gap: style.gap * scale,
    );
    Widget message(String text, {Widget? action}) => Padding(
      padding: padding,
      child: Column(
        mainAxisAlignment: MainAxisAlignment.center,
        crossAxisAlignment: _cross(align),
        children: [
          Text(
            text,
            textAlign: align,
            style: VelaTypography.bodyLg.copyWith(color: c.textSecondary),
          ),
          if (action != null) ...[const SizedBox(height: VelaSpace.s3), action],
        ],
      ),
    );
    return switch (ref.watch(lyricsProvider(trackId))) {
      AsyncData(value: null) => message('Ehhez a számhoz nincs dalszöveg.'),
      AsyncData(:final value?) when value.instrumental => message('Instrumentális szám – nincs szövege.'),
      AsyncData(:final value?) when value.synced => _SyncedLyrics(
        key: ValueKey(trackId),
        lyrics: value,
        trackId: trackId,
        style: scaled,
        align: align,
        padding: padding,
      ),
      AsyncData(:final value?) => _PlainLyrics(lyrics: value, style: scaled, align: align, padding: padding),
      AsyncError() => message(
        'A dalszöveg nem tölthető be.',
        action: GestureDetector(
          onTap: () => ref.invalidate(lyricsProvider(trackId)),
          child: Text(
            'Újra',
            style: VelaTypography.body.copyWith(color: c.actionAccentText, fontWeight: FontWeight.w600),
          ),
        ),
      ),
      _ => const SizedBox(),
    };
  }
}

CrossAxisAlignment _cross(TextAlign a) => switch (a) {
  TextAlign.center => CrossAxisAlignment.center,
  TextAlign.right || TextAlign.end => CrossAxisAlignment.end,
  _ => CrossAxisAlignment.start,
};

/// A szöveg széleinél halványodó sáv (a sorok fent és lent beleolvadnak a háttérbe).
Widget _fadeEdges(Widget child) => ShaderMask(
  blendMode: BlendMode.dstIn,
  shaderCallback: (r) => const LinearGradient(
    begin: Alignment.topCenter,
    end: Alignment.bottomCenter,
    colors: [Color(0x00FFFFFF), Color(0xFFFFFFFF), Color(0xFFFFFFFF), Color(0x00FFFFFF)],
    stops: [0, 0.14, 0.86, 1],
  ).createShader(r),
  child: child,
);

class _PlainLyrics extends StatelessWidget {
  const _PlainLyrics({required this.lyrics, required this.style, required this.align, required this.padding});
  final api.Lyrics lyrics;
  final LyricsStyle style;
  final TextAlign align;
  final EdgeInsets padding;

  @override
  Widget build(BuildContext context) {
    final text = TextStyle(
      fontFamily: VelaTypography.title.fontFamily,
      fontFamilyFallback: VelaTypography.title.fontFamilyFallback,
      fontSize: style.size * 0.8,
      fontWeight: style.weight,
      height: 1.35,
      color: context.vela.textPrimary.withValues(alpha: 0.82),
    );
    return _fadeEdges(
      ListView(
        padding: padding.add(const EdgeInsets.symmetric(vertical: 48)),
        children: [
          for (final l in lyrics.lines)
            Padding(
              padding: EdgeInsets.only(bottom: l.text.isEmpty ? style.gap : style.gap * 0.4),
              child: l.text.isEmpty ? const SizedBox() : Text(l.text, textAlign: align, style: text),
            ),
        ],
      ),
    );
  }
}

class _SyncedLyrics extends ConsumerStatefulWidget {
  const _SyncedLyrics({super.key, required this.lyrics, required this.trackId, required this.style, required this.align, required this.padding});
  final api.Lyrics lyrics;
  final int trackId;
  final LyricsStyle style;
  final TextAlign align;
  final EdgeInsets padding;

  @override
  ConsumerState<_SyncedLyrics> createState() => _SyncedLyricsState();
}

class _SyncedLyricsState extends ConsumerState<_SyncedLyrics> with SingleTickerProviderStateMixin {
  /// A lejátszási idő (a késleltetéssel), képkockánként léptetve: a motor csak pár száz
  /// ezredmásodpercenként jelez, a kitöltés viszont folyamatos.
  final _clock = ValueNotifier<int>(0);
  final _scroll = ScrollController();
  late final Ticker _ticker = createTicker((_) => _tick());
  late List<GlobalKey> _keys = _makeKeys();
  int _basePosition = 0;
  final _since = Stopwatch();
  bool _playing = false;
  int _active = -1;
  DateTime _followPausedUntil = DateTime.fromMillisecondsSinceEpoch(0);
  bool _firstScroll = true;

  List<GlobalKey> _makeKeys() => [for (final _ in widget.lyrics.lines) GlobalKey()];

  @override
  void initState() {
    super.initState();
    final s = ref.read(playerProvider);
    _sync(s.position, s.playing, notify: false);
    _active = activeLyricLine(widget.lyrics.lines, _clock.value);
    WidgetsBinding.instance.addPostFrameCallback((_) => _follow());
  }

  @override
  void didUpdateWidget(covariant _SyncedLyrics old) {
    super.didUpdateWidget(old);
    if (old.lyrics != widget.lyrics) {
      _keys = _makeKeys();
      _firstScroll = true;
    }
  }

  @override
  void dispose() {
    _ticker.dispose();
    _scroll.dispose();
    _clock.dispose();
    super.dispose();
  }

  void _sync(Duration position, bool playing, {bool notify = true}) {
    _basePosition = position.inMilliseconds;
    _since
      ..reset()
      ..start();
    _playing = playing;
    if (playing && !_ticker.isActive) _ticker.start();
    if (!playing && _ticker.isActive) _ticker.stop();
    _tick(notify: notify);
  }

  void _tick({bool notify = true}) {
    final offset = ref.read(lyricsOffsetProvider(widget.trackId));
    final now = _basePosition + (_playing ? _since.elapsedMilliseconds : 0) - offset;
    _clock.value = now;
    final active = activeLyricLine(widget.lyrics.lines, now);
    if (notify && active != _active && mounted) {
      setState(() => _active = active);
      WidgetsBinding.instance.addPostFrameCallback((_) => _follow());
    }
  }

  /// Az aktuális sor a nézet felső harmadába (ha a hallgató épp nem görget).
  void _follow() {
    if (!mounted || DateTime.now().isBefore(_followPausedUntil)) return;
    final i = math.max(0, _active);
    if (i >= _keys.length) return;
    final ctx = _keys[i].currentContext;
    if (ctx == null) return;
    final instant = _firstScroll || MediaQuery.maybeDisableAnimationsOf(context) == true;
    _firstScroll = false;
    Scrollable.ensureVisible(ctx, alignment: 0.38, duration: instant ? Duration.zero : VelaMotion.lyricsScroll, curve: VelaMotion.standard);
  }

  void _seekTo(api.LyricLine line) {
    final offset = ref.read(lyricsOffsetProvider(widget.trackId));
    ref.read(playerProvider.notifier).seek(Duration(milliseconds: math.max(0, (line.ms ?? 0) + offset)));
    _followPausedUntil = DateTime.fromMillisecondsSinceEpoch(0);
  }

  @override
  Widget build(BuildContext context) {
    ref.listen(playerProvider.select((s) => (s.position, s.playing)), (_, n) => _sync(n.$1, n.$2));
    ref.listen(lyricsOffsetProvider(widget.trackId), (_, _) => _tick());
    final c = context.vela;
    final reduce = MediaQuery.maybeDisableAnimationsOf(context) == true;
    final lines = widget.lyrics.lines;
    final base = TextStyle(
      fontFamily: VelaTypography.title.fontFamily,
      fontFamilyFallback: VelaTypography.title.fontFamilyFallback,
      height: 1.2,
      color: c.textPrimary,
    );
    return LayoutBuilder(
      builder: (context, box) {
        final edge = box.maxHeight.isFinite ? box.maxHeight * 0.4 : 200.0;
        return NotificationListener<ScrollStartNotification>(
          onNotification: (n) {
            if (n.dragDetails != null) _followPausedUntil = DateTime.now().add(const Duration(seconds: 4));
            return false;
          },
          child: _fadeEdges(
            SingleChildScrollView(
              controller: _scroll,
              padding: widget.padding.add(EdgeInsets.symmetric(vertical: edge)),
              child: Column(
                crossAxisAlignment: _cross(widget.align),
                children: [
                  for (var i = 0; i < lines.length; i++)
                    Padding(
                      key: _keys[i],
                      padding: EdgeInsets.only(bottom: widget.style.gap),
                      child: GestureDetector(
                        behavior: HitTestBehavior.opaque,
                        onTap: () => _seekTo(lines[i]),
                        child: AnimatedDefaultTextStyle(
                          duration: reduce ? Duration.zero : VelaMotion.slow,
                          curve: VelaMotion.standard,
                          style: i == _active
                              ? base.copyWith(
                                  fontSize: widget.style.activeSize,
                                  fontWeight: widget.style.activeWeight,
                                  letterSpacing: widget.style.activeLetterSpacing,
                                )
                              : base.copyWith(
                                  fontSize: widget.style.size,
                                  fontWeight: widget.style.weight,
                                  color: c.textPrimary.withValues(alpha: _dim(i - _active)),
                                ),
                          textAlign: widget.align,
                          child: i == _active
                              ? _ActiveLine(line: lines[i], next: i + 1 < lines.length ? lines[i + 1] : null, clock: _clock, align: widget.align)
                              : Text(lines[i].text.isEmpty ? '♪' : lines[i].text, textAlign: widget.align),
                        ),
                      ),
                    ),
                ],
              ),
            ),
          ),
        );
      },
    );
  }

  /// A nem aktuális sorok halványsága a távolsággal (a terv szerint 0,55 → 0,18).
  static double _dim(int distance) {
    final d = distance.abs();
    if (d == 0) return 1;
    return math.max(0.18, 0.55 - 0.1 * (d - 1));
  }
}

/// Az aktuális sor: ami már elhangzott, fehér; a többi halvány (a következő sorig arányosan).
class _ActiveLine extends StatelessWidget {
  const _ActiveLine({required this.line, required this.next, required this.clock, required this.align});
  final api.LyricLine line;
  final api.LyricLine? next;
  final ValueNotifier<int> clock;
  final TextAlign align;

  @override
  Widget build(BuildContext context) {
    final text = line.text.isEmpty ? '♪' : line.text;
    final start = line.ms ?? 0;
    final end = math.max(start + 1, next?.ms ?? start + 4000);
    return ValueListenableBuilder<int>(
      valueListenable: clock,
      builder: (context, now, _) {
        final p = ((now - start) / (end - start)).clamp(0.0, 1.0);
        var cut = (p * text.length).round();
        // Ne vágjunk ketté egy UTF-16 párt.
        if (cut > 0 && cut < text.length && (text.codeUnitAt(cut - 1) & 0xFC00) == 0xD800) cut++;
        final color = DefaultTextStyle.of(context).style.color ?? const Color(0xFFFFFFFF);
        return Text.rich(
          TextSpan(
            children: [
              TextSpan(text: text.substring(0, cut)),
              TextSpan(
                text: text.substring(cut),
                style: TextStyle(color: color.withValues(alpha: 0.35)),
              ),
            ],
          ),
          textAlign: align,
        );
      },
    );
  }
}
