import 'package:flutter/gestures.dart';
import 'package:flutter/widgets.dart';

import '../theme.dart';
import '../vela_tokens.g.dart';

/// T3 idősáv a videókhoz: számonként (fejezetenként) szakaszokra bomlik, köztük kis rés; az
/// aktuális szakasz borostyán keretet kap. Rámutatáskor és húzás közben buborék mutatja a
/// képkockát és a szám nevét ([preview]). Húzás közben csak a buborék mozog, a tekerés
/// elengedéskor történik.
class VelaChapterSeekBar extends StatefulWidget {
  const VelaChapterSeekBar({
    super.key,
    required this.position,
    required this.duration,
    required this.starts,
    this.onSeek,
    this.preview,
    this.light = false,
    this.showTimes = true,
    this.timeLabel = _defaultLabel,
  });

  final Duration position;
  final Duration duration;

  /// A szakaszok kezdete (növekvő). Üres vagy egyelemű lista: egyetlen szakasz.
  final List<Duration> starts;
  final ValueChanged<Duration>? onSeek;

  /// A buborék tartalma egy időponthoz (képkocka és a szám neve); null: nincs buborék.
  final Widget Function(Duration at)? preview;

  /// Videó fölött: világosabb idők.
  final bool light;

  /// Az idők a sáv alatt (a lejátszósávban nem kellenek: ott a gombok mellett vannak).
  final bool showTimes;
  final String Function(Duration) timeLabel;

  static String _defaultLabel(Duration d) {
    final h = d.inHours, m = d.inMinutes % 60, s = (d.inSeconds % 60).toString().padLeft(2, '0');
    return h > 0 ? '$h:${m.toString().padLeft(2, '0')}:$s' : '$m:$s';
  }

  /// A buborék szélessége.
  static const bubbleWidth = 148.0;

  @override
  State<VelaChapterSeekBar> createState() => _VelaChapterSeekBarState();
}

class _VelaChapterSeekBarState extends State<VelaChapterSeekBar> {
  double? _drag;
  double? _hover;

  // A buborék a fedőrétegben (Overlay) jelenik meg, a sávhoz kötve: így egy vágó (ClipRRect)
  // szülő, pl. a lejátszósáv üvegpanele, sem vágja le.
  final _link = LayerLink();
  final _portal = OverlayPortalController();

  bool get _enabled => widget.onSeek != null && widget.duration > Duration.zero;

  double get _fraction {
    if (_drag != null) return _drag!;
    final total = widget.duration.inMicroseconds;
    if (total <= 0) return 0;
    return (widget.position.inMicroseconds / total).clamp(0.0, 1.0);
  }

  double _at(Offset local, double width) => width <= 0 ? 0 : (local.dx / width).clamp(0.0, 1.0);

  void _commit() {
    final f = _drag;
    setState(() => _drag = null);
    if (f != null) widget.onSeek?.call(widget.duration * f);
  }

  List<double> get _bounds {
    final total = widget.duration.inMicroseconds;
    if (total <= 0) return const [0];
    final list = [for (final s in widget.starts) (s.inMicroseconds / total).clamp(0.0, 1.0)]..sort();
    if (list.isEmpty || list.first > 0.001) list.insert(0, 0);
    return list;
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final bubbleAt = _drag ?? _hover;
    final shown = _drag != null ? widget.duration * _drag! : widget.position;
    final timeColor = widget.light ? const Color(0xCCFFFFFF) : c.textSecondary;
    return LayoutBuilder(builder: (context, box) {
      final w = box.maxWidth;
      final showBubble = bubbleAt != null && widget.preview != null;
      if (showBubble && !_portal.isShowing) {
        WidgetsBinding.instance.addPostFrameCallback((_) {
          if (mounted && !_portal.isShowing) _portal.show();
        });
      }
      final bubbleLeft = showBubble
          ? (bubbleAt * w - VelaChapterSeekBar.bubbleWidth / 2).clamp(0.0, (w - VelaChapterSeekBar.bubbleWidth).clamp(0.0, double.infinity))
          : 0.0;
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          MouseRegion(
            cursor: _enabled ? SystemMouseCursors.click : MouseCursor.defer,
            onHover: _enabled ? (e) => setState(() => _hover = _at(e.localPosition, w)) : null,
            onExit: (_) => setState(() => _hover = null),
            child: GestureDetector(
              behavior: HitTestBehavior.opaque,
              dragStartBehavior: DragStartBehavior.down,
              onTapDown: _enabled ? (d) => setState(() => _drag = _at(d.localPosition, w)) : null,
              onTapUp: _enabled ? (_) => _commit() : null,
              onHorizontalDragStart: _enabled ? (d) => setState(() => _drag = _at(d.localPosition, w)) : null,
              onHorizontalDragUpdate: _enabled ? (d) => setState(() => _drag = _at(d.localPosition, w)) : null,
              onHorizontalDragEnd: _enabled ? (_) => _commit() : null,
              onHorizontalDragCancel: () => setState(() => _drag = null),
              child: OverlayPortal(
                controller: _portal,
                overlayChildBuilder: (_) => !showBubble
                    ? const SizedBox.shrink()
                    : CompositedTransformFollower(
                        link: _link,
                        targetAnchor: Alignment.topLeft,
                        followerAnchor: Alignment.bottomLeft,
                        offset: Offset(bubbleLeft, -6),
                        child: Align(
                          alignment: Alignment.bottomLeft,
                          child: IgnorePointer(
                            child: SizedBox(width: VelaChapterSeekBar.bubbleWidth, child: widget.preview!(widget.duration * bubbleAt)),
                          ),
                        ),
                      ),
                child: CompositedTransformTarget(
                link: _link,
                child: SizedBox(
                height: 20,
                child: Stack(clipBehavior: Clip.none, children: [
                  Positioned.fill(
                    child: CustomPaint(
                      painter: _SegmentsPainter(
                        bounds: _bounds,
                        fraction: _fraction,
                        thick: _hover != null || _drag != null,
                        played: c.textPrimary,
                        rest: const Color(0x33FFFFFF),
                        current: c.brandAmber,
                      ),
                    ),
                  ),
                ]),
              ),
              ),
              ),
            ),
          ),
          if (widget.showTimes) ...[
            const SizedBox(height: 2),
            DefaultTextStyle(
              style: VelaTypography.mono.copyWith(color: timeColor),
              child: Row(
                mainAxisAlignment: MainAxisAlignment.spaceBetween,
                children: [Text(widget.timeLabel(shown)), Text(widget.timeLabel(widget.duration))],
              ),
            ),
          ],
        ],
      );
    });
  }
}

class _SegmentsPainter extends CustomPainter {
  _SegmentsPainter({required this.bounds, required this.fraction, required this.thick, required this.played, required this.rest, required this.current});

  /// A szakaszok kezdete 0–1 között (az első 0).
  final List<double> bounds;
  final double fraction;
  final bool thick;
  final Color played;
  final Color rest;
  final Color current;

  static const _gap = 2.0;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0) return;
    final h = thick ? 7.0 : 5.0;
    final top = (size.height - h) / 2;
    final x = size.width * fraction;
    final restPaint = Paint()..color = rest;
    final playedPaint = Paint()..color = played;
    final ring = Paint()
      ..color = current
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1;
    // Sok rövid szakasznál a rés elfogyasztaná a sávot: kisebb rés.
    final gap = bounds.length > size.width / 8 ? 0.0 : _gap;
    for (var i = 0; i < bounds.length; i++) {
      final from = size.width * bounds[i];
      final to = size.width * (i + 1 < bounds.length ? bounds[i + 1] : 1.0) - (i + 1 < bounds.length ? gap : 0);
      if (to <= from) continue;
      final r = RRect.fromLTRBR(from, top, to, top + h, const Radius.circular(3));
      canvas.drawRRect(r, restPaint);
      if (x > from) {
        canvas.save();
        canvas.clipRect(Rect.fromLTRB(from, top - 1, x.clamp(from, to), top + h + 1));
        canvas.drawRRect(r, playedPaint);
        canvas.restore();
      }
      if (bounds.length > 1 && x >= from && x < to + gap) canvas.drawRRect(r.inflate(1), ring);
    }
    if (thick) canvas.drawCircle(Offset(x, size.height / 2), 6, playedPaint);
  }

  @override
  bool shouldRepaint(_SegmentsPainter old) =>
      old.fraction != fraction || old.thick != thick || old.bounds.length != bounds.length || old.played != played;
}

/// A T3 buborék tartalma: a képkocka (16:9) és alatta a szám neve az idővel.
class VelaSeekPreview extends StatelessWidget {
  const VelaSeekPreview({super.key, required this.image, required this.label});

  /// A képkocka (pl. hálózati kép); null: üres keret.
  final Widget? image;
  final String label;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Column(mainAxisSize: MainAxisSize.min, children: [
      Container(
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(8),
          border: Border.all(color: const Color(0x40FFFFFF)),
          color: const Color(0xFF111114),
          boxShadow: const [BoxShadow(color: Color(0x99000000), blurRadius: 18, offset: Offset(0, 6))],
        ),
        child: ClipRRect(
          borderRadius: BorderRadius.circular(7),
          child: AspectRatio(aspectRatio: 16 / 9, child: image ?? const SizedBox()),
        ),
      ),
      const SizedBox(height: 4),
      Container(
        padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
        decoration: BoxDecoration(color: const Color(0xB3000000), borderRadius: BorderRadius.circular(5)),
        child: Text(label,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            textAlign: TextAlign.center,
            style: VelaTypography.bodySm.copyWith(fontSize: 11.5, fontWeight: FontWeight.w600, color: c.textPrimary)),
      ),
    ]);
  }
}
