import 'package:flutter/widgets.dart';

/// A belépés és a párosítás háttere: meleg borostyán és ibolya fény a sötét alapon, jobbra
/// fent hideg kék (B – Borítófény).
class LoginBackground extends StatelessWidget {
  const LoginBackground({super.key});

  @override
  Widget build(BuildContext context) {
    return const Stack(
      fit: StackFit.expand,
      children: [
        ColoredBox(color: Color(0xFF08080A)),
        _Glow(center: Alignment(-0.55, 0.35), radius: 0.9, color: Color(0x99B4630F)),
        _Glow(center: Alignment(-0.05, 0.95), radius: 0.75, color: Color(0x80651F78)),
        _Glow(center: Alignment(0.95, -0.85), radius: 0.8, color: Color(0x661D3E6E)),
      ],
    );
  }
}

class _Glow extends StatelessWidget {
  const _Glow({required this.center, required this.radius, required this.color});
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
