import 'dart:math' as math;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

import 'file_details.dart';
import 'top_bar.dart';

/// A jelút: forrás → lejátszó → átvitel → kimenet, és hogy bit-perfect-e.
class SignalPath extends ConsumerWidget {
  const SignalPath({super.key, this.bare = false});

  /// Keret és háttér nélkül (a felugró panelben).
  final bool bare;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final state = ref.watch(playerProvider);
    final asio = ref.watch(outputSettingsProvider.select((o) => o.asio));
    final item = state.current;
    final source = state.source ?? (item == null ? null : ref.watch(trackViewProvider(item)).format);
    final output = state.output;
    final verdict = state.verdict;
    final device = state.device;
    final (bitPerfect, status) = switch ((state.outputError, verdict)) {
      (final String _, _) => (false, 'Kimeneti hiba'),
      (null, final PathVerdict v) => (v.bitPerfect, v.chipText),
      _ => (false, 'Megnyitás…'),
    };
    return SignalPathPanel(
      framed: !bare,
      bitPerfect: bitPerfect,
      statusText: status,
      accent: source == null ? null : _accent(context, qualityOf(source)),
      steps: [
        SignalStep('Forrás', source == null ? '–' : sourceLine(source)),
        SignalStep('Lejátszó', source == null ? '–' : decoderLine(source, output)),
        SignalStep('Átvitel', output == null ? '–' : transportLine(output)),
        SignalStep('Kimenet', device == null ? '–' : outputLine(shortDeviceName(device), asio: asio, shared: output?.shared ?? false)),
      ],
    );
  }

  static Color _accent(BuildContext context, Quality q) => switch (q) {
        Quality.hiRes => context.vela.qualityHires,
        Quality.cd => context.vela.qualityCd,
        _ => context.vela.qualityDsd,
      };
}

/// A bit-perfect pont és felirat; kattintásra a jelút felugró panelje.
class VerdictChip extends ConsumerWidget {
  const VerdictChip({super.key, this.color});
  final Color? color;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final s = ref.watch(playerProvider);
    // Távvezérléskor a lejátszó eszköz jelútja (ahogy jelenti).
    final remote = s.remote?.format?.split(' · ').skip(1).join(' · ');
    final (dot, text) = switch ((s.outputError, s.verdict)) {
      _ when s.remote != null => (remote == 'Bit-perfect' ? c.statusSuccess : c.textMuted, remote == null || remote.isEmpty ? s.remote!.name : remote),
      (final String _, _) => (c.statusWarning, 'Kimeneti hiba'),
      (null, final PathVerdict v) => (v.bitPerfect ? c.statusSuccess : c.statusWarning, v.chipText),
      _ => (c.textMuted, s.playing ? 'Megnyitás…' : ''),
    };
    if (text.isEmpty) return const SizedBox();
    // Automix-átmenet közben arany jelzés: szándékos, átmeneti keverés.
    final automix = s.outputError == null && s.verdict != null && s.automix.active != null;
    return Tooltip(
      message: 'A jelút',
      child: Semantics(
        button: true,
        label: 'Jelút: $text',
        child: MouseRegion(
          cursor: SystemMouseCursors.click,
          child: GestureDetector(
            onTap: s.remote != null ? null : () => showSignalPopup(context),
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
              decoration: BoxDecoration(
                borderRadius: BorderRadius.circular(VelaRadius.pill),
                color: automix ? c.brandAmber.withValues(alpha: 0.1) : const Color(0x0AFFFFFF),
                border: automix ? Border.all(color: c.brandAmber.withValues(alpha: 0.4)) : null,
              ),
              child: Row(mainAxisSize: MainAxisSize.min, children: [
                StatusDot(color: automix ? c.brandAmber : dot, size: 7),
                const SizedBox(width: 7),
                Flexible(child: Text(text, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodySm.copyWith(color: color ?? c.textPrimary))),
              ]),
            ),
          ),
        ),
      ),
    );
  }
}

/// A jelút felugró panelben, a megnyitó elem fölött (jobbra igazítva). Esc vagy kattintás
/// mellé: bezárás.
Future<void> showSignalPopup(BuildContext context) {
  final box = context.findRenderObject() as RenderBox?;
  final anchor = box == null ? null : box.localToGlobal(Offset.zero) & box.size;
  return showGeneralDialog<void>(
    context: context,
    barrierDismissible: true,
    barrierLabel: 'Bezárás',
    barrierColor: Colors.transparent,
    transitionDuration: VelaMotion.fast,
    pageBuilder: (context, _, _) => _SignalPopup(anchor: anchor),
    transitionBuilder: (context, a, _, child) => FadeTransition(
      opacity: a,
      child: ScaleTransition(alignment: Alignment.bottomRight, scale: Tween(begin: 0.96, end: 1.0).animate(CurvedAnimation(parent: a, curve: VelaMotion.standard)), child: child),
    ),
  );
}

class _SignalPopup extends ConsumerWidget {
  const _SignalPopup({required this.anchor});
  final Rect? anchor;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final asio = ref.watch(outputSettingsProvider.select((o) => o.asio));
    final screen = MediaQuery.sizeOf(context);
    const width = 430.0;
    final a = anchor ?? Rect.fromLTWH(screen.width - 40, screen.height - 104, 0, 0);
    final right = math.max(16.0, screen.width - a.right - 8);
    final above = a.top > screen.height / 2;
    return Stack(children: [
      Positioned(
        right: math.min(right, screen.width - width - 16),
        bottom: above ? screen.height - a.top + 12 : null,
        top: above ? null : a.bottom + 12,
        width: width,
        child: Material(
          type: MaterialType.transparency,
          child: Container(
            padding: const EdgeInsets.all(6),
            decoration: BoxDecoration(
              color: const Color(0xF012121A),
              borderRadius: BorderRadius.circular(18),
              border: Border.all(color: const Color(0x1AFFFFFF)),
              boxShadow: const [BoxShadow(color: Color(0x99000000), blurRadius: 70, offset: Offset(0, 30))],
            ),
            child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
              const SignalPath(bare: true),
              Padding(
                padding: const EdgeInsets.fromLTRB(22, 4, 22, 12),
                child: Row(children: [
                  Expanded(
                    child: Text(
                      asio ? 'ASIO-meghajtó' : 'WASAPI kizárólagos mód',
                      style: VelaTypography.meta.copyWith(color: c.textMuted),
                    ),
                  ),
                  TextButton(
                    onPressed: () {
                      Navigator.of(context).pop();
                      showFileDetails(context);
                    },
                    style: TextButton.styleFrom(foregroundColor: c.textSecondary, textStyle: VelaTypography.meta),
                    child: const Text('Fájladatok'),
                  ),
                  Text('Esc: bezárás', style: VelaTypography.meta.copyWith(color: c.textMuted)),
                ]),
              ),
            ]),
          ),
        ),
      ),
    ]);
  }
}
