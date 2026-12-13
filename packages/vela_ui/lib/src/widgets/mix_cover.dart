import 'package:material_ui/material_ui.dart';

import '../vela_tokens.g.dart';

/// A napi mixek borítójának színei (design/arculat/06-mix-boritok), a hangulatok sorrendjében:
/// nyugalom, energia, fókusz, esti.
enum MixArt {
  calm(Color(0xFF0E7490), Color(0xFF0B1F3A)),
  energy(Color(0xFFF59E0B), Color(0xFFB4231F)),
  focus(Color(0xFF7C3AED), Color(0xFF1E1B4B)),
  evening(Color(0xFFDB2777), Color(0xFF1E1035));

  const MixArt(this.top, this.bottom);
  final Color top;
  final Color bottom;
}

/// Mixborító: áttetsző vitorla és három sáv a hangulat színátmenetén, alul a „NAPI MIX” felirat
/// és a mix neve (ha [label] meg van adva).
class MixCover extends StatelessWidget {
  const MixCover({super.key, required this.art, this.kicker, this.label, this.radius = VelaRadius.card});
  final MixArt art;
  final String? kicker;
  final String? label;
  final double radius;

  @override
  Widget build(BuildContext context) {
    return ClipRRect(
      borderRadius: BorderRadius.circular(radius),
      child: AspectRatio(
        aspectRatio: 1,
        child: LayoutBuilder(builder: (context, box) {
          final w = box.maxWidth;
          return Stack(fit: StackFit.expand, children: [
            CustomPaint(painter: _MixPainter(art)),
            if (label != null)
              Positioned(
                left: w * 0.06,
                right: w * 0.06,
                bottom: w * 0.05,
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
                  if (kicker != null)
                    Text(kicker!, style: VelaTypography.labelCaps.copyWith(color: const Color(0xD9FFFFFF), fontSize: (w * 0.052).clamp(9, 12))),
                  Text(
                    label!,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: VelaTypography.titleSm.copyWith(color: Colors.white, fontWeight: FontWeight.w700, fontSize: (w * 0.085).clamp(13, 22)),
                  ),
                ]),
              ),
          ]);
        }),
      ),
    );
  }
}

class _MixPainter extends CustomPainter {
  const _MixPainter(this.art);
  final MixArt art;

  @override
  void paint(Canvas canvas, Size size) {
    final s = size.width / 100;
    final rect = Offset.zero & size;
    // A terv: x1=0 y1=0 → x2=0,6 y2=1.
    canvas.drawRect(
      rect,
      Paint()
        ..shader = LinearGradient(begin: Alignment.topLeft, end: const Alignment(0.2, 1), colors: [art.top, art.bottom]).createShader(rect),
    );
    final sail = Path()
      ..moveTo(14 * s, 12 * s)
      ..lineTo(50 * s, 86 * s)
      ..lineTo(50 * s, 26 * s)
      ..close();
    canvas.drawPath(sail, Paint()..color = const Color(0x2BFFFFFF));
    void bar(double x, double y, double h, int alpha) => canvas.drawRRect(
          RRect.fromRectAndRadius(Rect.fromLTWH(x * s, y * s, 7 * s, h * s), Radius.circular(3.5 * s)),
          Paint()..color = Color.fromARGB(alpha, 255, 255, 255),
        );
    bar(58, 24, 52, 140);
    bar(68, 20, 36, 102);
    bar(78, 17, 20, 71);
  }

  @override
  bool shouldRepaint(_MixPainter old) => old.art != art;
}
