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
  });

  final Duration position;

  /// `null`, ha a hossz nem ismert (ilyenkor nem tekerhető).
  final Duration? duration;
  final ValueChanged<Duration>? onSeek;
  final String Function(Duration) timeLabel;

  /// Kiemelt szakasz (pl. az Automix-átmenet) a hossz arányában, borostyánszínnel; átmenet
  /// közben ([highlightStrong]) erősebben.
  final (double, double)? highlight;
  final bool highlightStrong;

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
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        LayoutBuilder(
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
                height: 17,
                child: CustomPaint(
                  painter: _TrackPainter(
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
        ),
        const SizedBox(height: 4),
        DefaultTextStyle(
          style: VelaTypography.mono.copyWith(color: c.textSecondary),
          child: Row(
            mainAxisAlignment: MainAxisAlignment.spaceBetween,
            children: [
              Text(widget.timeLabel(shown)),
              Text(widget.duration == null ? '–:––' : widget.timeLabel(widget.duration!)),
            ],
          ),
        ),
      ],
    );
  }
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
