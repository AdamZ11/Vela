import 'package:flutter/widgets.dart';
import 'package:vela_ui/vela_ui.dart';

/// A képernyő háttere a borító színéből: néhány elmosott folt a sötét alapon, ahogy a
/// tervben. Számváltáskor lassan átúszik az új színbe.
class CoverBackground extends StatelessWidget {
  const CoverBackground({super.key, required this.color});

  final Color color;

  @override
  Widget build(BuildContext context) {
    return TweenAnimationBuilder<Color?>(
      tween: ColorTween(end: color),
      duration: VelaMotion.coverBackgroundCrossfade,
      curve: VelaMotion.standard,
      builder: (context, c, _) {
        final base = c ?? color;
        final light = HSLColor.fromColor(base).withLightness(0.8).toColor();
        final dark = HSLColor.fromColor(base).withLightness(0.18).toColor();
        return Stack(
          fit: StackFit.expand,
          children: [
            const ColoredBox(color: Color(0xFF08080A)),
            _Blob(alignment: const Alignment(-0.6, -0.2), radius: 0.95, color: base.withValues(alpha: 0.75)),
            _Blob(alignment: const Alignment(0.6, 0.6), radius: 0.6, color: light.withValues(alpha: 0.12)),
            _Blob(alignment: const Alignment(0.4, -0.8), radius: 0.7, color: dark.withValues(alpha: 0.8)),
          ],
        );
      },
    );
  }
}

class _Blob extends StatelessWidget {
  const _Blob({required this.alignment, required this.radius, required this.color});

  final Alignment alignment;
  final double radius;
  final Color color;

  @override
  Widget build(BuildContext context) => DecoratedBox(
        decoration: BoxDecoration(
          gradient: RadialGradient(
            center: alignment,
            radius: radius,
            colors: [color, color.withValues(alpha: 0)],
            stops: const [0, 0.7],
          ),
        ),
      );
}
