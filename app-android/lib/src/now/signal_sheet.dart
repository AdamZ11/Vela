/// A jelút alsó lapon: forrás → (átkódolás) → lejátszó → átvitel → kimenet, és hogy
/// bit-perfect-e. Androidon a kimenet vagy bit-perfect USB, vagy a rendszer keverője.
library;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

import '../widgets.dart';

Future<void> showSignalSheet(BuildContext context) => showVelaSheet<void>(
      context,
      builder: (context) => const SingleChildScrollView(
        padding: EdgeInsets.fromLTRB(pageMargin - 6, 0, pageMargin - 6, 16),
        child: SignalPath(),
      ),
    );

/// A szerver átkódolja-e a számot (a cím `format` paramétere), és milyenre.
StreamQuality? transcodedAs(QueueItem? item) {
  if (item == null || !item.isServer) return null;
  final format = Uri.tryParse(item.location)?.queryParameters['format'];
  if (format == null) return null;
  return StreamQuality.values.where((q) => q.format == format).firstOrNull;
}

class SignalPath extends ConsumerWidget {
  const SignalPath({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final s = ref.watch(playerProvider);
    final item = s.current;
    if (item == null) {
      return Padding(
        padding: const EdgeInsets.all(24),
        child: Text('Most nem szól semmi. Indíts el egy számot, és itt látod, milyen úton jut a DAC-ig.',
            textAlign: TextAlign.center, style: VelaTypography.body.copyWith(color: c.textSecondary)),
      );
    }
    final view = ref.watch(trackViewProvider(item));
    final source = s.source ?? view.format;
    final output = s.output;
    final transcoded = transcodedAs(item);
    final track = item.track;
    final (bitPerfect, status) = switch ((s.outputError, s.verdict)) {
      (final String _, _) => (false, 'Kimeneti hiba'),
      _ when transcoded != null => (false, 'Átkódolva · ${transcoded.label}'),
      (null, final PathVerdict v) => (v.bitPerfect, v.chipText),
      _ => (false, 'Megnyitás…'),
    };
    return SignalPathPanel(
      framed: false,
      bitPerfect: bitPerfect,
      statusText: status,
      steps: [
        SignalStep(
          'Forrás',
          transcoded != null && track != null
              ? '${track.codecLabel} · ${track.resolution} · a szerveren'
              : (source == null ? '–' : sourceLine(source)),
        ),
        if (transcoded != null) SignalStep('Átkódolás', '${source == null ? transcoded.label : sourceLine(source)} · mobilnethez'),
        SignalStep('Lejátszó', source == null ? '–' : decoderLine(source, output)),
        SignalStep('Átvitel', output == null ? '–' : transportLine(output)),
        SignalStep(
          'Kimenet',
          s.device == null ? (s.outputError ?? '–') : outputLine(s.device!, shared: output?.shared ?? true, usb: !(output?.shared ?? true)),
        ),
      ],
    );
  }
}

/// A kimenet rövid neve a Most szól alján („USB-C DAC”, „Telefon hangszórója”).
String outputPill(PlayerViewState s) {
  final d = s.device;
  if (d == null) return 'Kimenet';
  return d;
}
