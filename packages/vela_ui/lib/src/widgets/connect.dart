import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../icons.dart';
import '../theme.dart';
import '../vela_tokens.g.dart';
import 'common.dart';

/// A Connect jele (design/arculat/05-funkcio-ikonok/vela-connect): kis vitorla, belőle három
/// színes ív – a hang átszáll egy másik eszközre.
///
/// [pulse]: kapcsolódás közben az ívek egymás után felvillannak (120 ms lépcső). [muted]:
/// szürke (nincs kapcsolat).
class ConnectGlyph extends StatefulWidget {
  const ConnectGlyph({super.key, this.size = 18, this.pulse = false, this.muted = false});
  final double size;
  final bool pulse;
  final bool muted;

  @override
  State<ConnectGlyph> createState() => _ConnectGlyphState();
}

class _ConnectGlyphState extends State<ConnectGlyph> with SingleTickerProviderStateMixin {
  late final _anim = AnimationController(vsync: this, duration: const Duration(milliseconds: 480));

  @override
  void initState() {
    super.initState();
    if (widget.pulse) _anim.repeat();
  }

  @override
  void didUpdateWidget(ConnectGlyph old) {
    super.didUpdateWidget(old);
    if (widget.pulse && !_anim.isAnimating) _anim.repeat();
    if (!widget.pulse && _anim.isAnimating) _anim.stop();
  }

  @override
  void dispose() {
    _anim.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return AnimatedBuilder(
      animation: _anim,
      builder: (context, _) => CustomPaint(
        size: Size.square(widget.size),
        painter: _ConnectPainter(
          sail: widget.muted ? c.textMuted : c.textPrimary,
          arcs: widget.muted ? [c.textMuted, c.textMuted, c.textMuted] : [c.brandAmber, c.brandPink, c.brandViolet],
          // Kapcsolódáskor egyszerre egy ív világít, a vitorlától kifelé haladva.
          lit: widget.pulse ? connectPulseArc(_anim.value) : null,
        ),
      ),
    );
  }
}

/// Kapcsolódáskor melyik ív világít az animáció [t] (0–1) pontján: 0, 1, 2 sorban, mindig
/// pontosan egy.
@visibleForTesting
int connectPulseArc(double t) => (t * 3).floor().clamp(0, 2);

class _ConnectPainter extends CustomPainter {
  _ConnectPainter({required this.sail, required this.arcs, this.lit});
  final Color sail;
  final List<Color> arcs;
  final int? lit;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.scale(size.width / 64);
    final fill = Paint()..color = sail;
    final edge = Paint()
      ..color = sail
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2
      ..strokeJoin = StrokeJoin.round;
    final sailPath = Path()
      ..moveTo(7, 21)
      ..lineTo(20, 48)
      ..lineTo(20, 25)
      ..close();
    canvas
      ..drawPath(sailPath, fill)
      ..drawPath(sailPath, edge);
    // Az ívek a tervből: (29,26)→(29,46) r=12, (37,19)→(37,53) r=21, (45,12)→(45,60) r=30.
    const arcs = [(29.0, 10.0, 12.0), (37.0, 17.0, 21.0), (45.0, 24.0, 30.0)];
    for (var i = 0; i < 3; i++) {
      final (x, half, r) = arcs[i];
      final center = Offset(x - math.sqrt(r * r - half * half), 36);
      final angle = math.asin(half / r);
      canvas.drawArc(
        Rect.fromCircle(center: center, radius: r),
        -angle,
        2 * angle,
        false,
        Paint()
          ..color = this.arcs[i].withValues(alpha: lit == null || lit == i ? 1.0 : 0.3)
          ..style = PaintingStyle.stroke
          ..strokeWidth = 4.5
          ..strokeCap = StrokeCap.round,
      );
    }
  }

  @override
  bool shouldRepaint(_ConnectPainter old) => old.lit != lit || old.sail != sail || old.arcs != arcs;
}

/// Egy eszköz a Connect választóban: ikon, név, alcím; a szóló eszköz borostyán kerettel és
/// mozgó hangoszlopokkal, az offline „offline” jelöléssel. Kapcsolódás közben a jel ívei
/// villognak; hiba esetén a sor megrázkódik, és „Nem érhető el” jelenik meg.
class ConnectDeviceTile extends StatefulWidget {
  const ConnectDeviceTile({
    super.key,
    required this.icon,
    required this.name,
    required this.subtitle,
    this.selected = false,
    this.playing = false,
    this.offline = false,
    this.pending = false,
    this.failure,
    this.failureSerial = 0,
    this.onTap,
  });

  final VelaIcons icon;
  final String name;
  final String subtitle;

  /// Itt szól (vagy ezt vezérli az app).
  final bool selected;
  final bool playing;
  final bool offline;
  final bool pending;

  /// A hiba szövege (pl. „Nem érhető el”); a [failureSerial] növelése rázza meg a sort.
  final String? failure;
  final int failureSerial;
  final VoidCallback? onTap;

  @override
  State<ConnectDeviceTile> createState() => _ConnectDeviceTileState();
}

class _ConnectDeviceTileState extends State<ConnectDeviceTile> with SingleTickerProviderStateMixin {
  late final _shake = AnimationController(vsync: this, duration: const Duration(milliseconds: 300));
  bool _hover = false;

  @override
  void didUpdateWidget(ConnectDeviceTile old) {
    super.didUpdateWidget(old);
    if (widget.failure != null && widget.failureSerial != old.failureSerial) _shake.forward(from: 0);
  }

  @override
  void dispose() {
    _shake.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final highlight = widget.selected || widget.pending;
    final failed = widget.failure != null;
    final tile = AnimatedContainer(
      duration: const Duration(milliseconds: 140),
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(VelaRadius.card),
        color: highlight
            ? c.brandAmber.withValues(alpha: 0.08)
            : _hover && !widget.offline
                ? const Color(0x0AFFFFFF)
                : Colors.transparent,
        border: Border.all(color: highlight ? c.brandAmber.withValues(alpha: 0.4) : Colors.transparent),
      ),
      child: Row(children: [
        Container(
          width: 36,
          height: 36,
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(VelaRadius.control),
            border: Border.all(color: c.borderDefault),
            color: const Color(0x08FFFFFF),
          ),
          alignment: Alignment.center,
          child: VelaSvgIcon(widget.icon, size: 18, color: widget.offline ? c.textMuted : c.textSecondary),
        ),
        const SizedBox(width: 12),
        Expanded(
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
            Text(
              widget.name,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: VelaTypography.body.copyWith(
                fontWeight: FontWeight.w600,
                color: widget.offline ? c.textMuted : (widget.selected ? c.brandAmber : c.textPrimary),
              ),
            ),
            Text(
              failed ? widget.failure! : widget.subtitle,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: VelaTypography.meta.copyWith(color: failed ? c.statusWarning : c.textMuted),
            ),
          ]),
        ),
        const SizedBox(width: 8),
        if (widget.pending)
          const ConnectGlyph(size: 20, pulse: true)
        else if (widget.selected)
          SizedBox(width: 18, height: 16, child: PlayingBars(playing: widget.playing, color: c.brandPink))
        else if (widget.offline)
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 3),
            decoration: BoxDecoration(borderRadius: BorderRadius.circular(4), border: Border.all(color: c.borderDefault)),
            child: Text('offline', style: VelaTypography.meta.copyWith(fontFamily: 'JetBrains Mono', fontSize: 11, color: c.textMuted)),
          ),
      ]),
    );
    return AnimatedBuilder(
      animation: _shake,
      builder: (context, child) {
        // ±6 px, háromszor, 300 ms alatt.
        final dx = _shake.isAnimating ? math.sin(_shake.value * math.pi * 6) * 6 : 0.0;
        return Transform.translate(offset: Offset(dx, 0), child: child);
      },
      child: Semantics(
        button: widget.onTap != null,
        selected: widget.selected,
        label: '${widget.name}, ${failed ? widget.failure : widget.subtitle}',
        excludeSemantics: true,
        child: MouseRegion(
          cursor: widget.onTap != null ? SystemMouseCursors.click : MouseCursor.defer,
          onEnter: (_) => setState(() => _hover = true),
          onExit: (_) => setState(() => _hover = false),
          child: GestureDetector(behavior: HitTestBehavior.opaque, onTap: widget.onTap, child: tile),
        ),
      ),
    );
  }
}
