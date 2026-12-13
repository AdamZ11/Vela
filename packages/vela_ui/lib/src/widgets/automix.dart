import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../theme.dart';
import '../vela_tokens.g.dart';

/// Az Automix jele (design/arculat/05-funkcio-ikonok/vela-automix): két keresztező görbe, a
/// kimenő fehér, a bejövő a Vela-színátmenettel.
///
/// [progress] átmenet közben 0–1: a kimenő görbe halványul, a bejövő erősödik. [muted]
/// kikapcsolt állapotban mindkettőt szürkén rajzolja.
class AutomixGlyph extends StatelessWidget {
  const AutomixGlyph({super.key, this.size = 18, this.progress, this.muted = false});
  final double size;
  final double? progress;
  final bool muted;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return CustomPaint(
      size: Size.square(size),
      painter: _GlyphPainter(
        outgoing: muted ? c.textMuted : c.textPrimary,
        gradient: muted ? [c.textMuted, c.textMuted] : [c.brandAmber, c.brandCoral, c.brandPink, c.brandViolet],
        progress: progress,
      ),
    );
  }
}

class _GlyphPainter extends CustomPainter {
  _GlyphPainter({required this.outgoing, required this.gradient, required this.progress});
  final Color outgoing;
  final List<Color> gradient;
  final double? progress;

  @override
  void paint(Canvas canvas, Size size) {
    final k = size.width / 64;
    canvas.scale(k);
    final p = progress;
    final stroke = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 5
      ..strokeCap = StrokeCap.round;
    final out = Path()
      ..moveTo(8, 20)
      ..cubicTo(26, 20, 38, 44, 56, 44);
    final inc = Path()
      ..moveTo(8, 44)
      ..cubicTo(26, 44, 38, 20, 56, 20);
    canvas.drawPath(out, stroke..color = outgoing.withValues(alpha: p == null ? 1 : 1 - 0.65 * p));
    final colors = [for (final g in gradient) g.withValues(alpha: p == null ? 1 : 0.35 + 0.65 * p)];
    final stops = colors.length == 4 ? const [0.0, 0.35, 0.7, 1.0] : null;
    canvas.drawPath(inc, stroke..shader = LinearGradient(colors: colors, stops: stops).createShader(const Rect.fromLTWH(8, 0, 48, 64)));
  }

  @override
  bool shouldRepaint(_GlyphPainter old) => old.progress != progress || old.outgoing != outgoing || old.gradient.first != gradient.first;
}

/// Kis kapcsoló (36 × 20) a design `.tg` mintája szerint: bekapcsolva zöld.
class VelaToggle extends StatelessWidget {
  const VelaToggle({super.key, required this.on, required this.label, this.onChanged});
  final bool on;
  final String label;
  final ValueChanged<bool>? onChanged;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final enabled = onChanged != null;
    return Semantics(
      toggled: on,
      enabled: enabled,
      label: label,
      child: Tooltip(
        message: label,
        waitDuration: const Duration(milliseconds: 600),
        child: MouseRegion(
          cursor: enabled ? SystemMouseCursors.click : MouseCursor.defer,
          child: GestureDetector(
            onTap: enabled ? () => onChanged!(!on) : null,
            child: AnimatedContainer(
              duration: VelaMotion.base,
              curve: Curves.easeOutCubic,
              width: 36,
              height: 20,
              padding: const EdgeInsets.all(2),
              alignment: on ? Alignment.centerRight : Alignment.centerLeft,
              decoration: BoxDecoration(
                color: on ? c.statusSuccess : const Color(0xFF3F3F46),
                borderRadius: BorderRadius.circular(999),
              ),
              child: Container(
                width: 16,
                height: 16,
                decoration: BoxDecoration(shape: BoxShape.circle, color: enabled ? c.textPrimary : c.textMuted),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Az átmenet hossza (2–16 mp): vékony sáv borostyán → rózsaszín színátmenettel.
class AutomixLengthSlider extends StatelessWidget {
  const AutomixLengthSlider({super.key, required this.seconds, required this.onChanged, this.min = 2, this.max = 16});
  final int seconds;
  final int min;
  final int max;
  final ValueChanged<int>? onChanged;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return SliderTheme(
      data: SliderTheme.of(context).copyWith(
        trackHeight: 4,
        trackShape: _GradientTrack([c.brandAmber, c.brandPink]),
        inactiveTrackColor: c.backgroundElevated,
        thumbColor: c.textPrimary,
        overlayColor: c.textPrimary.withValues(alpha: 0.1),
        activeTickMarkColor: Colors.transparent,
        inactiveTickMarkColor: Colors.transparent,
        thumbShape: const RoundSliderThumbShape(enabledThumbRadius: 7, elevation: 0, pressedElevation: 0),
        overlayShape: const RoundSliderOverlayShape(overlayRadius: 14),
        showValueIndicator: ShowValueIndicator.never,
      ),
      child: Slider(
        value: seconds.clamp(min, max).toDouble(),
        min: min.toDouble(),
        max: max.toDouble(),
        divisions: max - min,
        semanticFormatterCallback: (v) => '${v.round()} másodperc',
        onChanged: onChanged == null ? null : (v) => onChanged!(v.round()),
      ),
    );
  }
}

class _GradientTrack extends SliderTrackShape with BaseSliderTrackShape {
  const _GradientTrack(this.colors);
  final List<Color> colors;

  @override
  void paint(
    PaintingContext context,
    Offset offset, {
    required RenderBox parentBox,
    required SliderThemeData sliderTheme,
    required Animation<double> enableAnimation,
    required Offset thumbCenter,
    Offset? secondaryOffset,
    bool isEnabled = false,
    bool isDiscrete = false,
    required TextDirection textDirection,
  }) {
    final rect = getPreferredRect(parentBox: parentBox, offset: offset, sliderTheme: sliderTheme, isEnabled: isEnabled, isDiscrete: isDiscrete);
    final radius = Radius.circular(rect.height / 2);
    context.canvas.drawRRect(RRect.fromRectAndRadius(rect, radius), Paint()..color = sliderTheme.inactiveTrackColor ?? const Color(0xFF27272A));
    final active = Rect.fromLTRB(rect.left, rect.top, math.max(rect.left, thumbCenter.dx), rect.bottom);
    final paint = Paint()
      ..shader = LinearGradient(colors: isEnabled ? colors : [for (final c in colors) c.withValues(alpha: 0.4)]).createShader(rect);
    context.canvas.drawRRect(RRect.fromRectAndRadius(active, radius), paint);
  }
}

/// A „Következik” átmenete: a kimenő borító halványan, rajta a bejövő (PlayWinStates 02).
class OverlappingCovers extends StatelessWidget {
  const OverlappingCovers({super.key, required this.outgoing, required this.incoming, required this.size, this.radius = 6});
  final Widget outgoing;
  final Widget incoming;
  final double size;
  final double radius;

  @override
  Widget build(BuildContext context) => SizedBox(
        width: size * 1.6,
        height: size,
        child: Stack(children: [
          Positioned(left: 0, top: 0, child: Opacity(opacity: 0.55, child: SizedBox.square(dimension: size, child: outgoing))),
          Positioned(
            right: 0,
            top: 0,
            child: Container(
              decoration: BoxDecoration(
                borderRadius: BorderRadius.circular(radius + 1),
                boxShadow: const [BoxShadow(color: Color(0x8C000000), blurRadius: 12, offset: Offset(-4, 0))],
              ),
              child: SizedBox.square(dimension: size, child: incoming),
            ),
          ),
        ]),
      );
}

/// Az átmenet haladása: vékony sáv fehér → borostyán → ibolya színátmenettel.
class TransitionProgressBar extends StatelessWidget {
  const TransitionProgressBar({super.key, required this.value, this.height = 4});
  final double value;
  final double height;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Semantics(
      value: '${(value * 100).round()}%',
      child: ClipRRect(
        borderRadius: BorderRadius.circular(height),
        child: SizedBox(
          height: height,
          child: Stack(fit: StackFit.expand, children: [
            ColoredBox(color: c.backgroundElevated),
            FractionallySizedBox(
              alignment: Alignment.centerLeft,
              widthFactor: value.clamp(0.0, 1.0),
              child: DecoratedBox(
                decoration: BoxDecoration(gradient: LinearGradient(colors: [c.textPrimary, c.brandAmber, c.brandViolet])),
              ),
            ),
          ]),
        ),
      ),
    );
  }
}
