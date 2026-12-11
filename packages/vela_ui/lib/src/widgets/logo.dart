import 'package:flutter/widgets.dart';
import 'package:flutter_svg/flutter_svg.dart';

/// A Vela jele: a vitorla és mellette a négy spektrumsáv (arculati kézikönyv, 01-logo).
class VelaMark extends StatelessWidget {
  const VelaMark({super.key, this.height = 32});
  final double height;

  static const _svg = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="6.5 8 52 48">'
      '<path d="M8.75 10 L29.75 54 L29.75 18 Z" fill="#F4F4F5" stroke="#F4F4F5" stroke-width="2" stroke-linejoin="round"/>'
      '<rect x="35.75" y="17.2" width="4" height="32.6" rx="2" fill="#F0C46A"/>'
      '<rect x="41.25" y="15.1" width="4" height="23.2" rx="2" fill="#F5906B"/>'
      '<rect x="46.75" y="13.1" width="4" height="13.7" rx="2" fill="#EC6F9B"/>'
      '<rect x="52.25" y="11" width="4" height="4.3" rx="2" fill="#A78BFA"/>'
      '</svg>';

  @override
  Widget build(BuildContext context) => SvgPicture.string(_svg, height: height, semanticsLabel: 'Vela');
}

/// A „vela” felirat.
class VelaWordmark extends StatelessWidget {
  const VelaWordmark({super.key, this.height = 24, this.color = const Color(0xFFF4F4F5)});
  final double height;
  final Color color;

  @override
  Widget build(BuildContext context) {
    final hex = color.toARGB32().toRadixString(16).padLeft(8, '0').substring(2);
    final svg = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 117 44">'
        '<g fill="none" stroke="#$hex" stroke-width="5.5" stroke-linecap="round" stroke-linejoin="round">'
        '<path d="M3 12 L14 40 L25 12"/><path d="M35.5 26 H62.5 A13.5 13.5 0 1 0 58.5 35.5"/><path d="M74.5 3 V40"/>'
        '<path d="M86.5 26 A13.5 13.5 0 1 0 113.5 26 A13.5 13.5 0 1 0 86.5 26"/><path d="M113.5 12.5 V40"/></g></svg>';
    return SvgPicture.string(svg, height: height, excludeFromSemantics: true);
  }
}

/// Jel és felirat egymás mellett (oldalsáv, belépés).
class VelaLogo extends StatelessWidget {
  const VelaLogo({super.key, this.height = 28});
  final double height;

  @override
  Widget build(BuildContext context) => Semantics(
        label: 'Vela',
        child: Row(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.end,
          children: [
            VelaMark(height: height),
            SizedBox(width: height * 0.35),
            Padding(padding: EdgeInsets.only(bottom: height * 0.04), child: VelaWordmark(height: height * 0.72)),
          ],
        ),
      );
}
