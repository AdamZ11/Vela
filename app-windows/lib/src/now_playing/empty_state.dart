import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_ui/vela_ui.dart';

import '../open_files.dart';

/// Üres sor: mit lehet csinálni (behúzás, megnyitás).
class EmptyState extends ConsumerWidget {
  const EmptyState({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    return Center(
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 520),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            VelaSvgIcon(VelaIcons.folder, size: 40, color: c.textSecondary),
            const SizedBox(height: VelaSpace.s5),
            Text('Húzz ide egy albumot vagy zenefájlokat', textAlign: TextAlign.center, style: Theme.of(context).textTheme.headlineMedium),
            const SizedBox(height: VelaSpace.s3),
            Text(
              'FLAC, ALAC, WAV, AIFF, DSF és DFF – bit-perfect, kizárólagos módban.',
              textAlign: TextAlign.center,
              style: VelaTypography.bodyLg.copyWith(color: c.textSecondary),
            ),
            const SizedBox(height: VelaSpace.s8),
            Wrap(
              spacing: VelaSpace.s3,
              runSpacing: VelaSpace.s3,
              alignment: WrapAlignment.center,
              children: [
                PillButton(icon: VelaIcons.folder, label: 'Mappa megnyitása', primary: true, onPressed: () => pickFolder(ref)),
                PillButton(icon: VelaIcons.file, label: 'Fájlok megnyitása', onPressed: () => pickFiles(ref)),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

/// Kerek szélű gomb ikonnal (a tervben a „USB DAC · kizárólagos mód” gomb mintájára).
class PillButton extends StatefulWidget {
  const PillButton({super.key, required this.label, this.icon, this.onPressed, this.primary = false});

  final String label;
  final VelaIcons? icon;
  final VoidCallback? onPressed;
  final bool primary;

  @override
  State<PillButton> createState() => _PillButtonState();
}

class _PillButtonState extends State<PillButton> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final fg = widget.primary ? c.actionOnPrimary : c.textPrimary;
    final bg = widget.primary
        ? (_hover ? c.actionPrimary.withValues(alpha: 0.9) : c.actionPrimary)
        : (_hover ? const Color(0x80000000) : const Color(0x4D000000));
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: Semantics(
        button: true,
        label: widget.label,
        child: GestureDetector(
          onTap: widget.onPressed,
          child: AnimatedContainer(
            duration: VelaMotion.fast,
            height: 40,
            padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s4),
            decoration: BoxDecoration(
              color: bg,
              borderRadius: BorderRadius.circular(VelaRadius.pill),
              border: widget.primary ? null : Border.all(color: const Color(0x2EFFFFFF)),
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                if (widget.icon != null) ...[
                  VelaSvgIcon(widget.icon!, size: 18, color: fg),
                  const SizedBox(width: VelaSpace.s2),
                ],
                Text(widget.label, style: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w500, color: fg)),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
