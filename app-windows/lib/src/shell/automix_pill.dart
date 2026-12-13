import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../library/track_menu.dart';
import 'nav.dart';

/// Ki- és bekapcsolja az Automixot, visszajelzéssel (gomb, Ctrl+A, menü).
void toggleAutomix(WidgetRef ref) {
  final remote = ref.read(playerProvider).remote;
  final on = !(remote?.automix ?? ref.read(automixSettingsProvider).on);
  ref.read(playerProvider.notifier).setAutomix(on: on);
  ref.read(toastProvider.notifier).show(
        on ? 'Automix bekapcsolva' : 'Automix kikapcsolva',
        detail: on ? 'Az átmeneteknél keveredik, máshol bit-perfect marad' : 'Minden váltás bit-perfect és hézagmentes',
      );
}

/// Az Automix gombja a lejátszósávon: kattintásra ki/be, jobb gombbal gyorsmenü. Átmenet
/// közben körbefut rajta a haladás, és a jel két görbéje helyet cserél.
class AutomixPill extends ConsumerStatefulWidget {
  const AutomixPill({super.key});

  @override
  ConsumerState<AutomixPill> createState() => _AutomixPillState();
}

class _AutomixPillState extends ConsumerState<AutomixPill> {
  final _menu = MenuController();
  bool _hover = false;

  static const _lengths = [4, 6, 8, 10, 12, 16];

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final local = ref.watch(automixSettingsProvider);
    // Távvezérléskor a lejátszó eszköz Automixa.
    final remote = ref.watch(playerProvider.select((s) => s.remote));
    final settings = remote == null ? local : AutomixSettings(on: remote.automix, length: remote.automixLength.round());
    final active = ref.watch(playerProvider.select((s) => s.automix.active));
    final position = ref.watch(playerProvider.select((s) => s.position));
    final progress = active == null ? null : transitionProgress(active, position);
    final on = settings.on;
    final style = velaMenuItemStyle(context);
    Widget check(bool selected) => SizedBox(width: 16, child: selected ? VelaSvgIcon(VelaIcons.check, size: 14, color: c.textPrimary) : null);

    final tooltip = active != null
        ? 'Átúsztatás · ${transitionProgressText(active, position)}'
        : on
            ? 'Automix bekapcsolva · ${settings.length} mp-es átmenetek (Ctrl+A)'
            : 'Automix kikapcsolva · minden váltás bit-perfect (Ctrl+A)';
    final pill = AnimatedContainer(
      duration: VelaMotion.base,
      height: 28,
      padding: const EdgeInsets.fromLTRB(6, 0, 10, 0),
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(999),
        border: Border.all(color: on ? c.brandAmber.withValues(alpha: 0.35) : c.borderDefault),
        color: on ? c.brandAmber.withValues(alpha: _hover ? 0.14 : 0.08) : (_hover ? const Color(0x0FFFFFFF) : Colors.transparent),
      ),
      child: Row(mainAxisSize: MainAxisSize.min, children: [
        AutomixGlyph(size: 18, progress: progress, muted: !on),
        const SizedBox(width: 6),
        Text('Automix', style: VelaTypography.meta.copyWith(fontSize: 12, fontWeight: FontWeight.w500, color: on ? c.textPrimary : c.textSecondary)),
      ]),
    );

    return MenuAnchor(
      controller: _menu,
      style: velaMenuStyle(context),
      consumeOutsideTap: true,
      menuChildren: [
        MenuItemButton(
          style: style,
          leadingIcon: AutomixGlyph(size: 16, muted: on),
          shortcut: const SingleActivator(LogicalKeyboardKey.keyA, control: true),
          onPressed: () => toggleAutomix(ref),
          child: Text(on ? 'Automix kikapcsolása' : 'Automix bekapcsolása'),
        ),
        SubmenuButton(
          style: style,
          menuStyle: velaMenuStyle(context),
          leadingIcon: VelaSvgIcon(VelaIcons.clock, size: 16, color: c.textSecondary),
          menuChildren: [
            for (final l in _lengths)
              MenuItemButton(
                style: style,
                leadingIcon: check(settings.length == l),
                onPressed: () => ref.read(playerProvider.notifier).setAutomix(length: l),
                child: Text('$l mp'),
              ),
          ],
          child: Text('Átmenet · ${settings.length} mp'),
        ),
        if (active != null)
          MenuItemButton(
            style: style,
            leadingIcon: VelaSvgIcon(VelaIcons.next, size: 16, color: c.textSecondary),
            onPressed: ref.read(playerProvider.notifier).skipTransition,
            child: const Text('Átmenet kihagyása'),
          ),
        const Divider(height: 11, thickness: 1, indent: 4, endIndent: 4, color: Color(0x14FFFFFF)),
        MenuItemButton(
          style: style,
          leadingIcon: VelaSvgIcon(VelaIcons.settings, size: 16, color: c.textSecondary),
          onPressed: () => ref.read(navProvider.notifier).go(const SettingsDest(section: 'automix')),
          child: const Text('Automix beállításai…'),
        ),
      ],
      child: Tooltip(
        message: tooltip,
        waitDuration: const Duration(milliseconds: 500),
        child: Semantics(
          button: true,
          toggled: on,
          label: 'Automix',
          child: MouseRegion(
            cursor: SystemMouseCursors.click,
            onEnter: (_) => setState(() => _hover = true),
            onExit: (_) => setState(() => _hover = false),
            child: GestureDetector(
              onTap: () => toggleAutomix(ref),
              onSecondaryTapUp: (d) => _menu.open(position: d.localPosition),
              child: CustomPaint(
                foregroundPainter: progress == null ? null : _RingPainter(progress, [c.brandAmber, c.brandPink, c.brandViolet]),
                child: pill,
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// A haladás a gomb kerete mentén, a tetejének közepéről indulva.
class _RingPainter extends CustomPainter {
  _RingPainter(this.progress, this.colors);
  final double progress;
  final List<Color> colors;

  @override
  void paint(Canvas canvas, Size size) {
    final rect = Offset.zero & size;
    final r = size.height / 2;
    // Kézzel rajzolt út, hogy a felső él közepéről induljon az óramutató járásával.
    final path = Path()
      ..moveTo(size.width / 2, 0)
      ..lineTo(size.width - r, 0)
      ..arcToPoint(Offset(size.width - r, size.height), radius: Radius.circular(r))
      ..lineTo(r, size.height)
      ..arcToPoint(Offset(r, 0), radius: Radius.circular(r))
      ..close();
    final metric = path.computeMetrics().first;
    final part = metric.extractPath(0, metric.length * progress.clamp(0.0, 1.0));
    canvas.drawPath(
      part,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 2
        ..strokeCap = StrokeCap.round
        ..shader = LinearGradient(colors: colors).createShader(rect),
    );
  }

  @override
  bool shouldRepaint(_RingPainter old) => old.progress != progress;
}
