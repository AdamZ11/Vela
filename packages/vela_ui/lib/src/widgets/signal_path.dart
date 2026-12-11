import 'package:flutter/widgets.dart';

import '../theme.dart';
import '../vela_tokens.g.dart';

/// A jelút egy lépése (pl. „Forrás” – „FLAC · 24 bit · 96 kHz”).
@immutable
final class SignalStep {
  const SignalStep(this.title, this.detail);
  final String title;
  final String detail;
}

/// A jelút panel: a lépések a forrástól a kimenetig, jobbra fent az állapot
/// („Bit-perfect” zölden, vagy az ok borostyánnal).
class SignalPathPanel extends StatelessWidget {
  const SignalPathPanel({
    super.key,
    required this.steps,
    required this.bitPerfect,
    required this.statusText,
    this.title = 'Jelút',
    this.accent,
    this.framed = true,
  });

  final List<SignalStep> steps;
  final bool bitPerfect;
  final String statusText;
  final String title;

  /// A pontok és a vonal színe (alapból a DSD-ibolya, ahogy a tervben).
  final Color? accent;

  /// Saját keret és háttér (egy felugró panelben nem kell).
  final bool framed;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final accent = this.accent ?? c.qualityDsd;
    final (dot, text) = bitPerfect ? (c.statusSuccess, c.statusSuccessText) : (c.statusWarning, c.statusWarning);
    return Container(
      padding: const EdgeInsets.fromLTRB(22, VelaSpace.s5, 22, 6),
      decoration: framed
          ? BoxDecoration(
              color: c.playerOverlayPanel,
              border: Border.all(color: c.borderDefault),
              borderRadius: BorderRadius.circular(14),
            )
          : null,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Text(title, style: VelaTypography.body.copyWith(fontSize: 15, fontWeight: FontWeight.w600, color: c.textPrimary)),
              const Spacer(),
              AnimatedSwitcher(
                duration: VelaMotion.base,
                child: Row(
                  key: ValueKey(statusText),
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Container(width: 8, height: 8, decoration: BoxDecoration(color: dot, shape: BoxShape.circle)),
                    const SizedBox(width: VelaSpace.s2),
                    Text(statusText, style: VelaTypography.bodySm.copyWith(color: text)),
                  ],
                ),
              ),
            ],
          ),
          const SizedBox(height: 18),
          for (final (i, step) in steps.indexed)
            _Step(step: step, accent: accent, last: i == steps.length - 1, background: c.backgroundBase),
        ],
      ),
    );
  }
}

class _Step extends StatelessWidget {
  const _Step({required this.step, required this.accent, required this.last, required this.background});

  final SignalStep step;
  final Color accent;
  final bool last;
  final Color background;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return IntrinsicHeight(
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          SizedBox(
            width: 20,
            child: Stack(
              alignment: Alignment.topCenter,
              children: [
                if (!last)
                  Positioned(
                    top: 18,
                    bottom: 0,
                    child: Container(width: 2, color: accent.withValues(alpha: 0.25)),
                  ),
                Container(
                  width: 20,
                  height: 20,
                  decoration: BoxDecoration(
                    color: last ? accent : background,
                    shape: BoxShape.circle,
                    border: Border.all(color: accent, width: 2),
                  ),
                ),
              ],
            ),
          ),
          const SizedBox(width: 14),
          Expanded(
            child: Padding(
              padding: const EdgeInsets.only(bottom: VelaSpace.s4),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(step.title, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary, height: 1.4)),
                  const SizedBox(height: 3),
                  Text(step.detail, style: VelaTypography.mono.copyWith(color: c.textSecondary)),
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }
}
