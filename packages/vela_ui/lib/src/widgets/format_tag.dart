import 'package:flutter/widgets.dart';

import '../theme.dart';
import '../vela_tokens.g.dart';

/// A címke színvilága. A minőségi színek: Hi-Res borostyán, DSD ibolya, CD szürke.
enum TagTone { neutral, hiRes, dsd, cd, lossy, success, warning }

/// Technikai címke (formátum, mintavétel, csatornák) – monospace, kerettel.
class FormatTag extends StatelessWidget {
  const FormatTag(this.text, {super.key, this.tone = TagTone.neutral});

  final String text;
  final TagTone tone;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final (fg, bg, border) = switch (tone) {
      TagTone.neutral || TagTone.cd => (c.qualityCd, const Color(0x14FFFFFF), const Color(0x33FFFFFF)),
      TagTone.hiRes => _tint(c.qualityHires),
      TagTone.dsd => _tint(c.qualityDsd),
      TagTone.lossy => _tint(c.qualityLossy),
      TagTone.success => _tint(c.statusSuccessText),
      TagTone.warning => _tint(c.statusWarning),
    };
    return Container(
      height: 22,
      padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s2),
      decoration: BoxDecoration(
        color: bg,
        border: Border.all(color: border),
        borderRadius: BorderRadius.circular(VelaRadius.chip),
      ),
      // A címke csak a szövegnyi széles, akkor is, ha a szülő kinyújtaná.
      child: Center(widthFactor: 1, child: Text(text, maxLines: 1, style: VelaTypography.mono.copyWith(color: fg, height: 1))),
    );
  }

  static (Color, Color, Color) _tint(Color c) => (
        c,
        c.withValues(alpha: VelaColorTokens.tintBackgroundAlpha),
        c.withValues(alpha: VelaColorTokens.tintBorderAlpha),
      );
}
