import 'package:flutter/widgets.dart';
import 'package:material_ui/material_ui.dart' show Tooltip;

import '../icons.dart';
import '../theme.dart';
import '../vela_tokens.g.dart';

/// Kerek, háttér nélküli ikongomb (48 px), felirattal (tooltip, képernyőolvasó).
class VelaIconButton extends StatefulWidget {
  const VelaIconButton({
    super.key,
    required this.icon,
    required this.label,
    this.onPressed,
    this.size = 48,
    this.iconSize = VelaIcon.sizeButton,
    this.active = false,
    this.background,
  });

  final VelaIcons icon;
  final String label;
  final VoidCallback? onPressed;
  final double size;
  final double iconSize;

  /// Bekapcsolt állapot (pl. keverés): kiemelő színnel.
  final bool active;
  final Color? background;

  @override
  State<VelaIconButton> createState() => _VelaIconButtonState();
}

class _VelaIconButtonState extends State<VelaIconButton> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final enabled = widget.onPressed != null;
    final color = !enabled
        ? c.textDisabled
        : widget.active
            ? c.actionAccent
            : _hover
                ? c.textPrimary
                : const Color(0xFFE4E4E7);
    return Tooltip(
      message: widget.label,
      child: Semantics(
        button: true,
        enabled: enabled,
        label: widget.label,
        child: MouseRegion(
          cursor: enabled ? SystemMouseCursors.click : MouseCursor.defer,
          onEnter: (_) => setState(() => _hover = true),
          onExit: (_) => setState(() => _hover = false),
          child: GestureDetector(
            onTap: widget.onPressed,
            child: AnimatedContainer(
              duration: VelaMotion.fast,
              width: widget.size,
              height: widget.size,
              decoration: BoxDecoration(
                shape: BoxShape.circle,
                color: _hover && enabled ? c.borderDefault : widget.background ?? const Color(0x00000000),
              ),
              alignment: Alignment.center,
              child: VelaSvgIcon(widget.icon, size: widget.iconSize, color: color),
            ),
          ),
        ),
      ),
    );
  }
}

/// A nagy, fehér lejátszás/szünet gomb; nyomásra a rugós görbével kicsit összehúzódik.
class VelaPlayButton extends StatefulWidget {
  const VelaPlayButton({super.key, required this.playing, this.onPressed, this.size = 72});

  final bool playing;
  final VoidCallback? onPressed;
  final double size;

  @override
  State<VelaPlayButton> createState() => _VelaPlayButtonState();
}

class _VelaPlayButtonState extends State<VelaPlayButton> {
  bool _down = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final label = widget.playing ? 'Szünet' : 'Lejátszás';
    return Tooltip(
      message: label,
      child: Semantics(
        button: true,
        label: label,
        child: MouseRegion(
          cursor: widget.onPressed != null ? SystemMouseCursors.click : MouseCursor.defer,
          child: GestureDetector(
            onTapDown: (_) => setState(() => _down = true),
            onTapUp: (_) => setState(() => _down = false),
            onTapCancel: () => setState(() => _down = false),
            onTap: widget.onPressed,
            child: AnimatedScale(
              scale: _down ? VelaMotion.scalePress : 1,
              duration: VelaMotion.fast,
              curve: VelaMotion.spring,
              child: Container(
                width: widget.size,
                height: widget.size,
                decoration: BoxDecoration(color: widget.onPressed != null ? c.actionPrimary : c.textDisabled, shape: BoxShape.circle),
                alignment: Alignment.center,
                child: AnimatedSwitcher(
                  duration: VelaMotion.fast,
                  child: VelaSvgIcon(
                    widget.playing ? VelaIcons.pause : VelaIcons.play,
                    key: ValueKey(widget.playing),
                    size: 28,
                    color: c.actionOnPrimary,
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
