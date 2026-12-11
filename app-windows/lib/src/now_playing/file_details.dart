import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

import '../library/playlist_widgets.dart';
import '../player_controller.dart';
import '../settings.dart';
import '../track_view.dart';

/// A szóló szám fájljának adatai párbeszédablakban („Fájladatok”, I billentyű).
Future<void> showFileDetails(BuildContext context) => showGlassDialog<void>(
      context,
      Builder(builder: (context) {
        final c = context.vela;
        return Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Text('Fájl és jelút', style: VelaTypography.title.copyWith(color: c.textPrimary, fontSize: 22)),
          const SizedBox(height: VelaSpace.s4),
          const FileDetails(labelWidth: 130),
          const SizedBox(height: VelaSpace.s4),
          Align(alignment: Alignment.centerRight, child: DialogButton(label: 'Bezárás', onPressed: () => Navigator.of(context).pop())),
        ]);
      }),
    );

/// A szóló fájl adatai és a teljes jelút.
class FileDetails extends ConsumerWidget {
  const FileDetails({super.key, this.labelWidth = 180});
  final double labelWidth;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final s = ref.watch(playerProvider);
    final asio = ref.watch(outputSettingsProvider.select((o) => o.asio));
    final item = s.current;
    if (item == null) return const SizedBox();
    final view = ref.watch(trackViewProvider(item));
    final source = s.source ?? view.format;
    final rows = <(String, String)>[
      ...view.details.take(2),
      if (source != null) ('Formátum', sourceLine(source)),
      if (source != null) ('Csatornák', channelsLabel(source.channels)),
      if (s.output != null) ('Kimenet formátuma', transportLine(s.output!)),
      if (s.device != null) ('Eszköz', '${s.device} · ${asio ? 'ASIO' : 'kizárólagos mód (WASAPI)'}'),
      if (s.verdict != null) ('Jelút', s.verdict!.bitPerfect ? 'Bit-perfect – a minták változatlanul jutnak a DAC-ig' : s.verdict!.reasons.join(' · ')),
      ...view.details.skip(2),
    ];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final (k, v) in rows)
          Padding(
            padding: const EdgeInsets.symmetric(vertical: VelaSpace.s2),
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                SizedBox(width: labelWidth, child: Text(k, style: VelaTypography.bodySm.copyWith(color: c.textSecondary))),
                Expanded(child: SelectableText(v, style: VelaTypography.mono.copyWith(color: c.textPrimary, fontSize: 13))),
              ],
            ),
          ),
      ],
    );
  }
}
