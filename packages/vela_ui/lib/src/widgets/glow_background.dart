import 'package:flutter/widgets.dart';

/// Fényfoltok a sötét alapon (B – Borítófény): a belépés, a párosítás és a mobil oldalak háttere.
class GlowBackground extends StatelessWidget {
  const GlowBackground({super.key, required this.spots, this.base = const Color(0xFF08080A)});
  final List<GlowSpot> spots;
  final Color base;

  @override
  Widget build(BuildContext context) => Stack(
        fit: StackFit.expand,
        children: [ColoredBox(color: base), ...spots],
      );
}

/// A belépés és a párosítás háttere: meleg borostyán és ibolya fény a sötét alapon, jobbra
/// fent hideg kék.
class LoginBackground extends StatelessWidget {
  const LoginBackground({super.key});

  @override
  Widget build(BuildContext context) => const GlowBackground(spots: [
        GlowSpot(center: Alignment(-0.55, 0.35), radius: 0.9, color: Color(0x99B4630F)),
        GlowSpot(center: Alignment(-0.05, 0.95), radius: 0.75, color: Color(0x80651F78)),
        GlowSpot(center: Alignment(0.95, -0.85), radius: 0.8, color: Color(0x661D3E6E)),
      ]);
}

/// Egy kör alakú, kifelé elhalványuló fényfolt.
class GlowSpot extends StatelessWidget {
  const GlowSpot({super.key, required this.center, required this.radius, required this.color});
  final Alignment center;
  final double radius;
  final Color color;

  @override
  Widget build(BuildContext context) => DecoratedBox(
        decoration: BoxDecoration(
          gradient: RadialGradient(center: center, radius: radius, colors: [color, color.withValues(alpha: 0)]),
        ),
      );
}
