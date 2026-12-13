import 'package:flutter/widgets.dart';
import 'package:flutter_svg/flutter_svg.dart';

import 'vela_tokens.g.dart';

/// A Vela vonalas ikonjai (24 × 24-es rács, 1,7 px vonal), a képernyőtervekből.
enum VelaIcons {
  play('<path d="M7 4l13 8-13 8z" fill="currentColor" stroke="none"/>'),
  pause('<path d="M8 5v14M16 5v14" stroke-width="2.6"/>'),
  previous('<path d="M19 20L9 12l10-8v16zM5 19V5"/>'),
  next('<path d="M5 4l10 8-10 8V4zM19 5v14"/>'),
  shuffle('<path d="M16 3h5v5M4 20L21 3M21 16v5h-5M15 15l6 6M4 4l5 5"/>'),
  repeat('<path d="M17 2l4 4-4 4M3 11V9a4 4 0 0 1 4-4h14M7 22l-4-4 4-4M21 13v2a4 4 0 0 1-4 4H3"/>'),
  chevronDown('<path d="M6 9l6 6 6-6"/>'),
  dac('<rect x="4" y="3" width="16" height="18" rx="2"/><circle cx="12" cy="14" r="4"/><circle cx="12" cy="7" r="1"/>'),
  plus('<path d="M12 5v14M5 12h14"/>'),
  folder('<path d="M3 7a2 2 0 0 1 2-2h4l2 3h8a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>'),
  file('<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5"/><circle cx="10" cy="16" r="2"/><path d="M12 16V10l3 1"/>'),
  check('<path d="M5 12l5 5L20 7"/>'),
  close('<path d="M6 6l12 12M18 6L6 18"/>');

  const VelaIcons(this.body);

  /// Az SVG tartalma (`<svg>` nélkül).
  final String body;

  String svg(double strokeWidth) =>
      '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" '
      'stroke-width="$strokeWidth" stroke-linecap="round" stroke-linejoin="round">$body</svg>';
}

/// Egy ikon a megadott méretben és színben (alapból a szöveg színe). A méretek és a
/// vonalvastagság a tokenekből ([VelaIcon]).
class VelaSvgIcon extends StatelessWidget {
  const VelaSvgIcon(this.icon, {super.key, this.size = VelaIcon.sizeButton, this.color, this.strokeWidth = VelaIcon.strokeWidth});

  final VelaIcons icon;
  final double size;
  final Color? color;
  final double strokeWidth;

  @override
  Widget build(BuildContext context) {
    final color = this.color ?? DefaultTextStyle.of(context).style.color ?? const Color(0xFFF4F4F5);
    return SvgPicture.string(
      icon.svg(strokeWidth),
      width: size,
      height: size,
      theme: SvgTheme(currentColor: color),
    );
  }
}
