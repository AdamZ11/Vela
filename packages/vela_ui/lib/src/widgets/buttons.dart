import 'dart:math' as math;

import 'package:flutter/widgets.dart';
import 'package:material_ui/material_ui.dart' show Tooltip;

import '../icons.dart';
import '../theme.dart';
import '../vela_tokens.g.dart';

/// Kerek, háttér nélküli ikongomb (48 px), felirattal (tooltip, képernyőolvasó).
class VelaIconButton extends StatefulWidget {
  const VelaIconButton({
    super.key,
    required this.icon,
    required this.label,
    this.onPressed,
    this.size = 48,
    this.iconSize = VelaIcon.sizeButton,
    this.active = false,
    this.background,
  }) : _heart = false;

  /// Kedvenc gomb: a szív kedvencnek jelöléskor dobban ([HeartIcon]).
  const VelaIconButton.heart({
    super.key,
    required bool filled,
    required this.label,
    this.onPressed,
    this.size = 48,
    this.iconSize = VelaIcon.sizeButton,
    this.background,
  })  : icon = filled ? VelaIcons.heartFilled : VelaIcons.heart,
        active = filled,
        _heart = true;

  final bool _heart;
  final VelaIcons icon;
  final String label;
  final VoidCallback? onPressed;
  final double size;
  final double iconSize;

  /// Bekapcsolt állapot (pl. keverés): kiemelő színnel.
  final bool active;
  final Color? background;

  @override
  State<VelaIconButton> createState() => _VelaIconButtonState();
}

class _VelaIconButtonState extends State<VelaIconButton> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final enabled = widget.onPressed != null;
    final color = !enabled
        ? c.textDisabled
        : widget.active
            ? c.actionAccent
            : _hover
                ? c.textPrimary
                : const Color(0xFFE4E4E7);
    return Tooltip(
      message: widget.label,
      child: Semantics(
        button: true,
        enabled: enabled,
        label: widget.label,
        child: MouseRegion(
          cursor: enabled ? SystemMouseCursors.click : MouseCursor.defer,
          onEnter: (_) => setState(() => _hover = true),
          onExit: (_) => setState(() => _hover = false),
          child: GestureDetector(
            onTap: widget.onPressed,
            child: AnimatedContainer(
              duration: VelaMotion.fast,
              width: widget.size,
              height: widget.size,
              decoration: BoxDecoration(
                shape: BoxShape.circle,
                color: _hover && enabled ? c.borderDefault : widget.background ?? const Color(0x00000000),
              ),
              alignment: Alignment.center,
              child: widget._heart
                  ? HeartIcon(filled: widget.active, size: widget.iconSize, color: color, filledColor: color)
                  : VelaSvgIcon(widget.icon, size: widget.iconSize, color: color),
            ),
          ),
        ),
      ),
    );
  }
}

/// A nagy, fehér lejátszás/szünet gomb; nyomásra a rugós görbével kicsit összehúzódik.
class VelaPlayButton extends StatefulWidget {
  const VelaPlayButton({super.key, required this.playing, this.onPressed, this.size = 72, this.loading = false, this.loadingRing = false});

  final bool playing;
  final VoidCallback? onPressed;
  final double size;

  /// Töltés (ugrás, tekerés után, vagy ha elfogyott az adat): forgó jel, és addig nem nyomható.
  final bool loading;

  /// Töltés közben a gomb körül forgó, színátmenetes gyűrű jelzi a töltést (a gombban marad az
  /// ikon); különben a gombban forog egy ív.
  final bool loadingRing;

  @override
  State<VelaPlayButton> createState() => _VelaPlayButtonState();
}

class _VelaPlayButtonState extends State<VelaPlayButton> {
  bool _down = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final loading = widget.loading;
    final onPressed = loading ? null : widget.onPressed;
    final label = loading ? 'Töltés…' : (widget.playing ? 'Szünet' : 'Lejátszás');
    return Tooltip(
      message: label,
      child: Semantics(
        button: true,
        enabled: onPressed != null,
        label: label,
        child: MouseRegion(
          cursor: onPressed != null ? SystemMouseCursors.click : MouseCursor.defer,
          child: GestureDetector(
            onTapDown: onPressed == null ? null : (_) => setState(() => _down = true),
            onTapUp: onPressed == null ? null : (_) => setState(() => _down = false),
            onTapCancel: () => setState(() => _down = false),
            onTap: onPressed,
            child: AnimatedScale(
              scale: _down ? VelaMotion.scalePress : 1,
              duration: VelaMotion.fast,
              curve: VelaMotion.spring,
              child: _withRing(context, loading && widget.loadingRing, Container(
                width: widget.size,
                height: widget.size,
                decoration: BoxDecoration(color: widget.onPressed != null || loading ? c.actionPrimary : c.textDisabled, shape: BoxShape.circle),
                alignment: Alignment.center,
                child: AnimatedSwitcher(
                  duration: VelaMotion.fast,
                  child: loading && !widget.loadingRing
                      ? LoadingArc(key: const ValueKey('töltés'), size: (widget.size * 0.42).clamp(16.0, 30.0), color: c.actionOnPrimary)
                      : VelaSvgIcon(
                          widget.playing ? VelaIcons.pause : VelaIcons.play,
                          key: ValueKey(widget.playing),
                          size: 28,
                          color: c.actionOnPrimary,
                        ),
                ),
              )),
            ),
          ),
        ),
      ),
    );
  }

  Widget _withRing(BuildContext context, bool on, Widget button) {
    // Gyűrű nélkül a gomb mérete nem változik.
    if (!widget.loadingRing) return button;
    final gap = (widget.size * 0.12).clamp(5.0, 9.0);
    return SizedBox.square(
      dimension: widget.size + 2 * gap,
      child: Stack(alignment: Alignment.center, children: [
        AnimatedOpacity(
          opacity: on ? 1 : 0,
          duration: VelaMotion.base,
          child: on ? _GradientRing(size: widget.size + 2 * gap) : SizedBox.square(dimension: widget.size + 2 * gap),
        ),
        button,
      ]),
    );
  }
}

/// A lejátszógomb körül forgó, a márka színátmenetével rajzolt ív (töltés).
class _GradientRing extends StatefulWidget {
  const _GradientRing({required this.size});
  final double size;

  @override
  State<_GradientRing> createState() => _GradientRingState();
}

class _GradientRingState extends State<_GradientRing> with SingleTickerProviderStateMixin {
  late final AnimationController _c = AnimationController(vsync: this, duration: const Duration(milliseconds: 1200))..repeat();

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final still = MediaQuery.maybeDisableAnimationsOf(context) ?? false;
    return Semantics(
      label: 'Töltés',
      child: SizedBox.square(
        dimension: widget.size,
        child: CustomPaint(painter: _RingPainter(still ? null : _c, [c.brandAmber, c.brandCoral, c.brandPink, c.brandViolet])),
      ),
    );
  }
}

class _RingPainter extends CustomPainter {
  _RingPainter(this.t, this.colors) : super(repaint: t);
  final Animation<double>? t;
  final List<Color> colors;

  @override
  void paint(Canvas canvas, Size size) {
    const stroke = 3.0;
    final rect = (Offset.zero & size).deflate(stroke / 2);
    canvas.drawArc(rect, 0, 2 * math.pi, false, Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = stroke
      ..color = const Color(0x24FFFFFF));
    final start = (t?.value ?? 0) * 2 * math.pi - math.pi / 2;
    canvas.save();
    canvas.translate(size.width / 2, size.height / 2);
    canvas.rotate(start);
    canvas.translate(-size.width / 2, -size.height / 2);
    final paint = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = stroke
      ..strokeCap = StrokeCap.round
      ..shader = SweepGradient(colors: [...colors, colors.first.withValues(alpha: 0)], stops: const [0, 0.25, 0.5, 0.75, 1]).createShader(rect);
    canvas.drawArc(rect, 0.05, math.pi * 1.1, false, paint);
    canvas.restore();
  }

  @override
  bool shouldRepaint(_RingPainter old) => old.colors != colors;
}

/// Forgó ív (töltés jele): a lejátszógombban és a mini lejátszóban.
class LoadingArc extends StatefulWidget {
  const LoadingArc({super.key, this.size = 22, this.color, this.stroke});
  final double size;
  final Color? color;
  final double? stroke;

  @override
  State<LoadingArc> createState() => _LoadingArcState();
}

class _LoadingArcState extends State<LoadingArc> with SingleTickerProviderStateMixin {
  late final AnimationController _c = AnimationController(vsync: this, duration: const Duration(milliseconds: 1100))..repeat();

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Semantics(
        label: 'Töltés',
        child: SizedBox.square(
          dimension: widget.size,
          child: CustomPaint(
            painter: _ArcPainter(_c, widget.color ?? context.vela.textPrimary, widget.stroke ?? (widget.size / 8).clamp(2.0, 3.5)),
          ),
        ),
      );
}

class _ArcPainter extends CustomPainter {
  _ArcPainter(this.t, this.color, this.stroke) : super(repaint: t);
  final Animation<double> t;
  final Color color;
  final double stroke;

  @override
  void paint(Canvas canvas, Size size) {
    final rect = (Offset.zero & size).deflate(stroke / 2);
    // Az ív hossza lélegzik (rövid → hosszú → rövid), közben körbefordul.
    final phase = t.value;
    final sweep = 0.6 + 3.2 * Curves.easeInOut.transform(phase < 0.5 ? phase * 2 : 2 - phase * 2);
    final start = phase * 2 * 3.141592653589793 * 1.5;
    canvas.drawArc(
      rect,
      start,
      sweep,
      false,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = stroke
        ..strokeCap = StrokeCap.round
        ..color = color,
    );
  }

  @override
  bool shouldRepaint(_ArcPainter old) => old.color != color || old.stroke != stroke;
}

/// Szív ikon: kedvencnek jelöléskor „dobban”, és egy halvány gyűrű tágul körülötte;
/// visszavonáskor kicsit összehúzódik. Csökkentett mozgásnál csak vált.
class HeartIcon extends StatefulWidget {
  const HeartIcon({super.key, required this.filled, this.size = 24, this.color, this.filledColor});
  final bool filled;
  final double size;

  /// Üresen (alapból az elsődleges szövegszín).
  final Color? color;

  /// Telten (alapból a márka rózsaszíne).
  final Color? filledColor;

  @override
  State<HeartIcon> createState() => _HeartIconState();
}

class _HeartIconState extends State<HeartIcon> with SingleTickerProviderStateMixin {
  late final AnimationController _c = AnimationController(vsync: this, duration: const Duration(milliseconds: 520), value: 1);
  bool _pop = false;

  static final _beat = TweenSequence<double>([
    TweenSequenceItem(tween: Tween(begin: 1.0, end: 1.35).chain(CurveTween(curve: Curves.easeOut)), weight: 30),
    TweenSequenceItem(tween: Tween(begin: 1.35, end: 0.9).chain(CurveTween(curve: Curves.easeInOut)), weight: 25),
    TweenSequenceItem(tween: Tween(begin: 0.9, end: 1.0).chain(CurveTween(curve: Curves.easeOut)), weight: 45),
  ]);
  static final _shrink = TweenSequence<double>([
    TweenSequenceItem(tween: Tween(begin: 1.0, end: 0.78).chain(CurveTween(curve: Curves.easeOut)), weight: 40),
    TweenSequenceItem(tween: Tween(begin: 0.78, end: 1.0).chain(CurveTween(curve: Curves.easeOut)), weight: 60),
  ]);

  @override
  void didUpdateWidget(HeartIcon old) {
    super.didUpdateWidget(old);
    if (old.filled != widget.filled && MediaQuery.maybeDisableAnimationsOf(context) != true) {
      _pop = widget.filled;
      _c.duration = Duration(milliseconds: _pop ? 520 : 260);
      _c.forward(from: 0);
    }
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final pink = widget.filledColor ?? c.brandPink;
    final size = widget.size;
    final icon = VelaSvgIcon(widget.filled ? VelaIcons.heartFilled : VelaIcons.heart, size: size, color: widget.filled ? pink : (widget.color ?? c.textPrimary));
    return AnimatedBuilder(
      animation: _c,
      child: icon,
      builder: (context, child) {
        final t = _c.value;
        return SizedBox.square(
          dimension: size,
          child: Stack(clipBehavior: Clip.none, alignment: Alignment.center, children: [
            if (_pop && t < 1)
              Positioned(
                left: -size / 2,
                top: -size / 2,
                width: size * 2,
                height: size * 2,
                child: IgnorePointer(child: CustomPaint(painter: _HeartRing(t, pink))),
              ),
            Transform.scale(scale: (_pop ? _beat : _shrink).transform(t), child: child),
          ]),
        );
      },
    );
  }
}

class _HeartRing extends CustomPainter {
  _HeartRing(this.t, this.color);
  final double t;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final p = Curves.easeOut.transform((t / 0.7).clamp(0.0, 1.0));
    if (p >= 1) return;
    final r = size.width / 2 * (0.35 + 0.6 * p);
    canvas.drawCircle(
      size.center(Offset.zero),
      r,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = size.width * 0.05 * (1 - p) + 0.5
        ..color = color.withValues(alpha: 0.6 * (1 - p)),
    );
  }

  @override
  bool shouldRepaint(_HeartRing old) => old.t != t || old.color != color;
}
