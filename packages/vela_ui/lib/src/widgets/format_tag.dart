import 'package:material_ui/material_ui.dart';

import '../theme.dart';
import '../vela_tokens.g.dart';

/// A címke színvilága. A minőségi színek: Hi-Res borostyán, DSD ibolya, CD szürke.
enum TagTone { neutral, hiRes, dsd, cd, lossy, mqa, success, warning }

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
      TagTone.mqa => _tint(_mqa(context)),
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

  /// Az MQA színe (türkiz), hogy a Hi-Res aranyától és a DSD lilájától is elváljon.
  static Color _mqa(BuildContext context) =>
      Theme.of(context).brightness == Brightness.dark ? const Color(0xFF5FD0C0) : const Color(0xFF00796B);

  static (Color, Color, Color) _tint(Color c) => (
        c,
        c.withValues(alpha: VelaColorTokens.tintBackgroundAlpha),
        c.withValues(alpha: VelaColorTokens.tintBorderAlpha),
      );
}

/// MQA-jelvény: a fájl MQA (a DAC bontja ki, ha bit-perfect kapja).
class MqaTag extends StatelessWidget {
  const MqaTag({super.key});

  @override
  Widget build(BuildContext context) => const Tooltip(
        message: 'MQA: az MQA-képes DAC bontja ki, ha bit-perfect kapja',
        child: FormatTag('MQA', tone: TagTone.mqa),
      );
}

/// Szókimondó tartalom jele (EXPLICIT): kis „E” négyzet a cím mellett.
class ExplicitMark extends StatelessWidget {
  const ExplicitMark({super.key, this.size = 16});
  final double size;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Semantics(
      label: 'Szókimondó',
      child: Tooltip(
        message: 'Szókimondó (EXPLICIT)',
        child: Container(
          width: size,
          height: size,
          alignment: Alignment.center,
          decoration: BoxDecoration(color: c.textMuted.withValues(alpha: 0.85), borderRadius: BorderRadius.circular(3)),
          child: ExcludeSemantics(
            child: Text('E', style: VelaTypography.mono.copyWith(fontSize: size * 0.68, height: 1, fontWeight: FontWeight.w700, color: c.backgroundBase)),
          ),
        ),
      ),
    );
  }
}
