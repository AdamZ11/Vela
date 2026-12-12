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
  close('<path d="M6 6l12 12M18 6L6 18"/>'),
  home('<path d="M4 10.5L12 4l8 6.5V19a1 1 0 0 1-1 1h-4.5v-6h-5v6H5a1 1 0 0 1-1-1z"/>'),
  search('<circle cx="11" cy="11" r="6.5"/><path d="M16 16l4.5 4.5"/>'),
  disc('<circle cx="12" cy="12" r="8.5"/><circle cx="12" cy="12" r="2.5"/>'),
  artist('<circle cx="12" cy="8" r="4"/><path d="M4.5 20.5c1.2-3.6 4-5.5 7.5-5.5s6.3 1.9 7.5 5.5"/>'),
  note('<path d="M9 18V6l11-2v12"/><circle cx="6.5" cy="18" r="2.5"/><circle cx="17.5" cy="16" r="2.5"/>'),
  lyrics('<path d="M4 7h16M7 12h10M10 17h4"/>'),
  settings('<circle cx="12" cy="12" r="3"/><path d="M10.11 4.95L10.35 2.64L13.65 2.64L13.89 4.95A7.3 7.3 0 0 1 15.65 5.68L17.45 4.22L19.78 6.55L18.32 8.35A7.3 7.3 0 0 1 19.05 10.11L21.36 10.35L21.36 13.65L19.05 13.89A7.3 7.3 0 0 1 18.32 15.65L19.78 17.45L17.45 19.78L15.65 18.32A7.3 7.3 0 0 1 13.89 19.05L13.65 21.36L10.35 21.36L10.11 19.05A7.3 7.3 0 0 1 8.35 18.32L6.55 19.78L4.22 17.45L5.68 15.65A7.3 7.3 0 0 1 4.95 13.89L2.64 13.65L2.64 10.35L4.95 10.11A7.3 7.3 0 0 1 5.68 8.35L4.22 6.55L6.55 4.22L8.35 5.68A7.3 7.3 0 0 1 10.11 4.95Z"/>'),
  heart('<path d="M12 20s-7.5-4.6-7.5-10.2A4.3 4.3 0 0 1 12 7.2a4.3 4.3 0 0 1 7.5 2.6C19.5 15.4 12 20 12 20z"/>'),
  heartFilled('<path d="M12 20s-7.5-4.6-7.5-10.2A4.3 4.3 0 0 1 12 7.2a4.3 4.3 0 0 1 7.5 2.6C19.5 15.4 12 20 12 20z" fill="currentColor"/>'),
  eye('<path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z"/><circle cx="12" cy="12" r="3"/>'),
  eyeOff('<path d="M4 4l16 16M10.6 6A9.6 9.6 0 0 1 12 5.5c6 0 9.5 6.5 9.5 6.5a17 17 0 0 1-3 3.7M6.7 6.9C4 8.6 2.5 12 2.5 12S6 18.5 12 18.5c1.6 0 3-.4 4.2-1.1M9.9 9.9a3 3 0 0 0 4.2 4.2"/>'),
  qr('<rect x="4" y="4" width="6" height="6" rx="1"/><rect x="14" y="4" width="6" height="6" rx="1"/><rect x="4" y="14" width="6" height="6" rx="1"/><path d="M14 14h2v2h-2zM18 18h2v2h-2zM14 18h2M18 14h2"/>'),
  refresh('<path d="M20 11a8 8 0 0 0-14.5-4.5L4 8M4 4v4h4M4 13a8 8 0 0 0 14.5 4.5L20 16M20 20v-4h-4"/>'),
  grid('<rect x="4" y="4" width="7" height="7" rx="1.5"/><rect x="13" y="4" width="7" height="7" rx="1.5"/><rect x="4" y="13" width="7" height="7" rx="1.5"/><rect x="13" y="13" width="7" height="7" rx="1.5"/>'),
  list('<path d="M9 6h11M9 12h11M9 18h11M4.5 6h.01M4.5 12h.01M4.5 18h.01" stroke-width="2"/>'),
  more('<path d="M5.5 12h.01M12 12h.01M18.5 12h.01" stroke-width="3"/>'),
  chevronLeft('<path d="M15 6l-6 6 6 6"/>'),
  chevronRight('<path d="M9 6l6 6-6 6"/>'),
  wifiOff('<path d="M4 4l16 16M8.5 16a5 5 0 0 1 7 0M5 12.5a10 10 0 0 1 4-2.3M19 12.5a10 10 0 0 0-2.4-1.7M2 9a14 14 0 0 1 4.3-2.6M22 9A14 14 0 0 0 11 5.3M12 20h.01"/>'),
  server('<rect x="4" y="4" width="16" height="7" rx="1.5"/><rect x="4" y="13" width="16" height="7" rx="1.5"/><path d="M8 7.5h.01M8 16.5h.01" stroke-width="2.4"/>'),
  monitor('<rect x="3" y="4" width="18" height="12" rx="1.5"/><path d="M8 20h8M12 16v4"/>'),
  phone('<rect x="7" y="2.5" width="10" height="19" rx="2"/><path d="M11 18.5h2"/>'),
  key('<circle cx="8" cy="15" r="4"/><path d="M11 12l8.5-8.5M16 7l2.5 2.5M14 9l2 2"/>'),
  logout('<path d="M14 4h4a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2h-4M10 16l-4-4 4-4M6 12h10"/>'),
  queue('<path d="M4 6h12M4 11h12M4 16h7M15 15.5V21l4.5-2.8z"/>'),
  info('<circle cx="12" cy="12" r="8.5"/><path d="M12 11v5M12 8h.01" stroke-width="2"/>'),
  warning('<path d="M12 4l9 16H3z"/><path d="M12 10v4M12 17h.01" stroke-width="2"/>'),
  trash('<path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/>'),
  pen('<path d="M4 20h4L19 9l-4-4L4 16z"/>'),
  user('<circle cx="12" cy="8" r="4"/><path d="M4 21a8 8 0 0 1 16 0"/>'),
  music('<path d="M9 18V5l11-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="17" cy="16" r="3"/>'),
  chevronUp('<path d="m6 15 6-6 6 6"/>'),
  dragHandle('<path d="M9 6h.01M15 6h.01M9 12h.01M15 12h.01M9 18h.01M15 18h.01" stroke-width="3"/>'),
  usb('<rect x="7" y="3" width="10" height="18" rx="2"/><circle cx="12" cy="15" r="2.5"/><path d="M10 7h4"/>'),
  speaker('<rect x="6" y="3" width="12" height="18" rx="2"/><circle cx="12" cy="14" r="3"/><path d="M12 7h.01"/>'),
  clock('<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>'),
  wifi('<path d="M2 9a15 15 0 0 1 20 0M5 12.5a10 10 0 0 1 14 0M8.5 16a5 5 0 0 1 7 0"/><path d="M12 19.5h.01" stroke-width="3"/>'),
  sparkle('<path d="M12 3c.7 5.3 3.7 8.3 9 9-5.3.7-8.3 3.7-9 9-.7-5.3-3.7-8.3-9-9 5.3-.7 8.3-3.7 9-9z"/>'),
  radio('<path d="M3.5 7l7 5-7 5z" fill="currentColor"/><path d="M14 9v6M17.5 7v10M21 10v4"/>'),
  bluetooth('<path d="M7 7.5l10 9-5 4.5V3l5 4.5-10 9"/>'),
  headphones('<path d="M4 15v-3a8 8 0 0 1 16 0v3"/><rect x="3" y="14" width="4.5" height="7" rx="1.5"/><rect x="16.5" y="14" width="4.5" height="7" rx="1.5"/>');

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
