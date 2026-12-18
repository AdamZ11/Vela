import 'package:flutter/gestures.dart';
import 'package:flutter/widgets.dart';

import '../theme.dart';
import '../vela_tokens.g.dart';

/// Folyamatjelző időkkel; kattintással vagy húzással tekerhető. Húzás közben csak az előnézet
/// mozog, a tekerés elengedéskor történik (így a motor egyetlen ugrást kap).
class VelaSeekBar extends StatefulWidget {
  const VelaSeekBar({
    super.key,
    required this.position,
    required this.duration,
    this.onSeek,
    this.timeLabel = _defaultLabel,
    this.highlight,
    this.highlightStrong = false,
    this.peaks,
    this.timesBeside = false,
  });

  /// Az idők a sáv két oldalán (a Most szól W5 terve szerint), nem alatta.
  final bool timesBeside;

  final Duration position;

  /// `null`, ha a hossz nem ismert (ilyenkor nem tekerhető).
  final Duration? duration;
  final ValueChanged<Duration>? onSeek;
  final String Function(Duration) timeLabel;

  /// Kiemelt szakasz (pl. az Automix-átmenet) a hossz arányában, borostyánszínnel; átmenet
  /// közben ([highlightStrong]) erősebben.
  final (double, double)? highlight;
  final bool highlightStrong;

  /// A szám hullámformája (0–255 közötti sávmagasságok): ha megvan, vonal helyett hullámforma
  /// látszik, a lejátszott rész a márka színátmenetével (H2).
  final List<int>? peaks;

  static String _defaultLabel(Duration d) => '${d.inMinutes}:${(d.inSeconds % 60).toString().padLeft(2, '0')}';

  @override
  State<VelaSeekBar> createState() => _VelaSeekBarState();
}

class _VelaSeekBarState extends State<VelaSeekBar> {
  double? _drag;
  bool _hover = false;

  bool get _enabled => widget.onSeek != null && (widget.duration?.inMicroseconds ?? 0) > 0;

  double get _fraction {
    if (_drag != null) return _drag!;
    final total = widget.duration?.inMicroseconds ?? 0;
    if (total <= 0) return 0;
    return (widget.position.inMicroseconds / total).clamp(0.0, 1.0);
  }

  double _at(Offset local, double width) => width <= 0 ? 0 : (local.dx / width).clamp(0.0, 1.0);

  void _commit() {
    final f = _drag;
    setState(() => _drag = null);
    final d = widget.duration;
    if (f != null && d != null) widget.onSeek?.call(d * f);
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final shown = _drag != null && widget.duration != null ? widget.duration! * _drag! : widget.position;
    final active = _enabled && (_hover || _drag != null);
    final bar = LayoutBuilder(
          builder: (context, box) => MouseRegion(
            cursor: _enabled ? SystemMouseCursors.click : MouseCursor.defer,
            onEnter: (_) => setState(() => _hover = true),
            onExit: (_) => setState(() => _hover = false),
            child: GestureDetector(
              behavior: HitTestBehavior.opaque,
              dragStartBehavior: DragStartBehavior.down,
              onTapDown: _enabled ? (d) => setState(() => _drag = _at(d.localPosition, box.maxWidth)) : null,
              onTapUp: _enabled ? (_) => _commit() : null,
              onHorizontalDragStart: _enabled ? (d) => setState(() => _drag = _at(d.localPosition, box.maxWidth)) : null,
              onHorizontalDragUpdate: _enabled ? (d) => setState(() => _drag = _at(d.localPosition, box.maxWidth)) : null,
              onHorizontalDragEnd: _enabled ? (_) => _commit() : null,
              onHorizontalDragCancel: () => setState(() => _drag = null),
              child: SizedBox(
                height: widget.peaks == null ? 17 : 34,
                child: CustomPaint(
                  painter: widget.peaks != null
                      ? _WavePainter(
                          peaks: widget.peaks!,
                          fraction: _fraction,
                          active: active,
                          colors: [c.brandAmber, c.brandCoral, c.brandPink, c.brandViolet],
                          rest: const Color(0x38FFFFFF),
                          head: c.textPrimary,
                          highlight: widget.highlight,
                          highlightColor: c.brandViolet.withValues(alpha: widget.highlightStrong ? 0.6 : 0.32),
                        )
                      : _TrackPainter(
                    fraction: _fraction,
                    thick: active,
                    track: const Color(0x26FFFFFF),
                    fill: c.textPrimary,
                    thumb: active,
                    highlight: widget.highlight,
                    highlightColor: c.brandAmber.withValues(alpha: widget.highlightStrong ? 0.7 : 0.35),
                  ),
                ),
              ),
            ),
          ),
        );
    final style = VelaTypography.mono.copyWith(color: c.textSecondary);
    final now = Text(widget.timeLabel(shown), style: style);
    final total = Text(widget.duration == null ? '–:––' : widget.timeLabel(widget.duration!), style: style);
    if (widget.timesBeside) {
      return Row(children: [
        SizedBox(width: 52, child: Align(alignment: Alignment.centerRight, child: now)),
        const SizedBox(width: 12),
        Expanded(child: bar),
        const SizedBox(width: 12),
        SizedBox(width: 52, child: total),
      ]);
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        bar,
        const SizedBox(height: 4),
        Row(mainAxisAlignment: MainAxisAlignment.spaceBetween, children: [now, total]),
      ],
    );
  }
}

/// H2: a hullámforma sávjai; a lejátszott rész a márka színátmenetével, a többi halványan, az
/// Automix-szakasz lilán; a lejátszási pontot fehér vonal jelöli.
class _WavePainter extends CustomPainter {
  _WavePainter({
    required this.peaks,
    required this.fraction,
    required this.active,
    required this.colors,
    required this.rest,
    required this.head,
    this.highlight,
    required this.highlightColor,
  });

  final List<int> peaks;
  final double fraction;
  final bool active;
  final List<Color> colors;
  final Color rest;
  final Color head;
  final (double, double)? highlight;
  final Color highlightColor;

  /// Ennyi képpont jut egy sávra (rés nélkül).
  static const _pitch = 4.5;

  @override
  void paint(Canvas canvas, Size size) {
    if (peaks.isEmpty || size.width <= 0) return;
    final n = (size.width / _pitch).floor().clamp(8, 160);
    final step = size.width / n;
    final bar = (step * 0.6).clamp(1.5, 4.0);
    final played = Paint()
      ..shader = LinearGradient(colors: colors, stops: const [0, 0.35, 0.7, 1]).createShader(Offset.zero & size);
    final idle = Paint()..color = rest;
    final mixed = Paint()..color = highlightColor;
    final x = size.width * fraction;
    // Kontraszt: a mai, erősen tömörített felvételek hangereje alig változik, ezért a szám saját
    // tartományát (a halk tized és a csúcs között) nyújtjuk ki, és a különbséget erősítjük.
    final sorted = [...peaks]..sort();
    final lo = sorted[(sorted.length * 0.1).floor()].toDouble();
    final hi = sorted.last.toDouble();
    final span = hi - lo < 8 ? 8.0 : hi - lo;
    for (var i = 0; i < n; i++) {
      // A sáv a hozzá tartozó szakasz legnagyobb értéke.
      final from = i * peaks.length ~/ n;
      final to = ((i + 1) * peaks.length ~/ n).clamp(from + 1, peaks.length);
      var v = 0;
      for (var j = from; j < to; j++) {
        if (peaks[j] > v) v = peaks[j];
      }
      final level = ((v - lo) / span).clamp(0.0, 1.0);
      final h = (0.1 + 0.9 * level * level) * size.height;
      final cx = step * (i + 0.5);
      final t = cx / size.width;
      final inMix = highlight != null && t >= highlight!.$1 && t <= highlight!.$2;
      final paint = cx <= x ? played : (inMix ? mixed : idle);
      canvas.drawRRect(
        RRect.fromLTRBR(cx - bar / 2, (size.height - h) / 2, cx + bar / 2, (size.height + h) / 2, Radius.circular(bar / 2)),
        paint,
      );
    }
    final headPaint = Paint()..color = head;
    if (active) canvas.drawCircle(Offset(x, size.height / 2), 6, headPaint);
    canvas.drawRRect(RRect.fromLTRBR(x - 1, -2, x + 1, size.height + 2, const Radius.circular(1)), headPaint);
  }

  @override
  bool shouldRepaint(_WavePainter old) =>
      old.fraction != fraction ||
      old.active != active ||
      !identical(old.peaks, peaks) ||
      old.highlight != highlight ||
      old.highlightColor != highlightColor;
}

class _TrackPainter extends CustomPainter {
  _TrackPainter({
    required this.fraction,
    required this.thick,
    required this.track,
    required this.fill,
    required this.thumb,
    this.highlight,
    this.highlightColor = const Color(0x00000000),
  });

  final double fraction;
  final bool thick;
  final Color track;
  final Color fill;
  final bool thumb;
  final (double, double)? highlight;
  final Color highlightColor;

  @override
  void paint(Canvas canvas, Size size) {
    final h = thick ? 7.0 : 5.0;
    final y = size.height / 2;
    final r = Radius.circular(h / 2);
    canvas.drawRRect(RRect.fromLTRBR(0, y - h / 2, size.width, y + h / 2, r), Paint()..color = track);
    if (highlight case (final a, final b)) {
      final (x0, x1) = (size.width * a.clamp(0.0, 1.0), size.width * b.clamp(0.0, 1.0));
      if (x1 > x0) canvas.drawRRect(RRect.fromLTRBR(x0, y - h / 2, x1, y + h / 2, r), Paint()..color = highlightColor);
    }
    final x = size.width * fraction;
    if (x > 0) {
      canvas.drawRRect(RRect.fromLTRBR(0, y - h / 2, x, y + h / 2, r), Paint()..color = fill);
    }
    if (thumb) canvas.drawCircle(Offset(x, y), 7, Paint()..color = fill);
  }

  @override
  bool shouldRepaint(_TrackPainter old) =>
      old.fraction != fraction ||
      old.thick != thick ||
      old.thumb != thumb ||
      old.fill != fill ||
      old.track != track ||
      old.highlight != highlight ||
      old.highlightColor != highlightColor;
}
