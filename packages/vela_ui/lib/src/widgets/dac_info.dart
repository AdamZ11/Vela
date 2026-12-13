import 'package:material_ui/material_ui.dart';

import '../icons.dart';
import '../theme.dart';
import '../vela_tokens.g.dart';

/// A DAC-adatlap: fejléc a DAC ikonjával, alatta címke–érték sorok (a motor adja magyarul).
/// [rows] `null`: még tölt; üres: nincs mit mondani.
class DacInfoList extends StatelessWidget {
  const DacInfoList({super.key, required this.title, required this.rows, this.error});
  final String title;
  final List<(String, String)>? rows;
  final String? error;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final gold = c.qualityHires;
    final rows = this.rows;
    return Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Row(children: [
        Container(
          width: 36,
          height: 36,
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(10),
            color: gold.withValues(alpha: 0.16),
            border: Border.all(color: gold.withValues(alpha: 0.4)),
          ),
          alignment: Alignment.center,
          child: VelaSvgIcon(VelaIcons.dac, size: 18, color: gold),
        ),
        const SizedBox(width: 12),
        Expanded(child: Text(title, style: VelaTypography.h2.copyWith(fontSize: 18, color: c.textPrimary))),
      ]),
      const SizedBox(height: 14),
      if (error case final e?)
        Text('Az adatlap nem olvasható: $e', style: VelaTypography.bodySm.copyWith(color: c.statusWarning, height: 1.45))
      else if (rows == null)
        const Padding(padding: EdgeInsets.all(18), child: Center(child: CircularProgressIndicator(strokeWidth: 2)))
      else if (rows.isEmpty)
        Text('Erről a kimenetről nincs adatlap.', style: VelaTypography.body.copyWith(color: c.textSecondary))
      else
        for (final (label, value) in rows)
          Padding(
            padding: const EdgeInsets.symmetric(vertical: 5),
            child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              SizedBox(
                width: 132,
                child: Text(label, style: VelaTypography.bodySm.copyWith(color: c.textMuted, height: 1.4)),
              ),
              Expanded(
                child: SelectableText(value, style: VelaTypography.bodySm.copyWith(color: c.textPrimary, height: 1.4)),
              ),
            ]),
          ),
    ]);
  }
}
