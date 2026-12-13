/// Automix (a Beállításokból és a teljes lejátszó Automix-gombjának hosszú nyomására):
/// ki/be, az átmenet hossza, a szerver illesztései és őszinte leírás a jelútról.
library;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../widgets.dart';

/// Ki/be kapcsolja az Automixot, visszajelzéssel.
void toggleAutomix(WidgetRef ref) {
  final remote = ref.read(playerProvider).remote;
  final on = !(remote?.automix ?? ref.read(automixSettingsProvider).on);
  ref.read(playerProvider.notifier).setAutomix(on: on);
  ref.read(toastProvider.notifier).show(
        on ? 'Automix bekapcsolva' : 'Automix kikapcsolva',
        detail: on ? 'Az átmeneteknél keveredik, máshol bit-perfect marad' : 'Minden váltás bit-perfect és hézagmentes',
      );
}

Future<void> openAutomixPage(BuildContext context) => Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => const AutomixPage()));

/// A kapcsoló alatti leírás: „8 mp átmenet, tempó- és hangnem-illesztés”.
String automixRowText(AutomixSettings settings, AutomixView view) {
  final summary = automixSummary(settings, view);
  return summary.replaceFirst(' mp · ', ' mp átmenet, ').replaceFirst(RegExp(r' mp$'), ' mp átmenet');
}

class AutomixPage extends ConsumerWidget {
  const AutomixPage({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final settings = ref.watch(automixSettingsProvider);
    final notifier = ref.read(automixSettingsProvider.notifier);
    final view = ref.watch(playerProvider.select((s) => s.automix));
    final known = settings.on && view.steps.isNotEmpty;
    Widget chip(String label, bool on, TagTone tone) => FormatTag(on ? label : '$label: ki', tone: on ? tone : TagTone.neutral);
    return Scaffold(
      backgroundColor: Colors.transparent,
      body: PageGlow(
        color: const Color(0xFF8A6A2A),
        child: SafeArea(
          bottom: false,
          child: ListView(padding: const EdgeInsets.only(bottom: 40), children: [
            const BackRow(),
            Padding(
              padding: const EdgeInsets.fromLTRB(pageMargin, 0, pageMargin, 16),
              child: Row(children: [
                const AutomixGlyph(size: 34),
                const SizedBox(width: 12),
                Text('Automix', style: VelaTypography.h1.copyWith(fontSize: 30, color: c.textPrimary)),
              ]),
            ),
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: pageMargin - 8),
              child: GlassPanel(
                radius: 18,
                padding: const EdgeInsets.fromLTRB(16, 8, 12, 12),
                child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                  Row(children: [
                    Expanded(
                      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                        Text('Automix', style: VelaTypography.bodyLg.copyWith(color: c.textPrimary)),
                        Text('DJ-szerű átmenetek tempó és hangnem szerint', style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
                      ]),
                    ),
                    Switch(value: settings.on, onChanged: notifier.setOn),
                  ]),
                  const Divider(height: 20, thickness: 1, color: Color(0x12FFFFFF)),
                  Row(children: [
                    Text('Átmenet', style: VelaTypography.bodyLg.copyWith(color: settings.on ? c.textPrimary : c.textMuted)),
                    const Spacer(),
                    Text('${settings.length} mp', style: VelaTypography.mono.copyWith(fontSize: 14, color: settings.on ? c.brandAmber : c.textMuted)),
                  ]),
                  AutomixLengthSlider(seconds: settings.length, onChanged: settings.on ? notifier.setLength : null),
                  Text('Ilyen hosszan szól együtt a két szám; rövid számoknál rövidebb lehet.', style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
                  if (known) ...[
                    const Divider(height: 24, thickness: 1, color: Color(0x12FFFFFF)),
                    Wrap(spacing: 8, runSpacing: 8, children: [
                      chip('Tempóillesztés', view.tempoMatch, TagTone.success),
                      chip('Hangnem-illesztés', view.keyMatch, TagTone.success),
                      chip('Albumon belül kikapcsol', view.skipAlbums, TagTone.cd),
                    ]),
                    const SizedBox(height: 6),
                    Text('Ezeket a szerver adminja állítja.', style: VelaTypography.bodySm.copyWith(color: c.textMuted)),
                  ],
                ]),
              ),
            ),
            Padding(
              padding: const EdgeInsets.fromLTRB(pageMargin - 8, 16, pageMargin - 8, 0),
              child: Container(
                padding: const EdgeInsets.all(14),
                decoration: BoxDecoration(
                  color: c.brandAmber.withValues(alpha: 0.08),
                  borderRadius: BorderRadius.circular(16),
                  border: Border.all(color: c.brandAmber.withValues(alpha: 0.3)),
                ),
                child: Text.rich(
                  const TextSpan(children: [
                    TextSpan(text: 'Csak az átmenet keveredik. ', style: TextStyle(fontWeight: FontWeight.w700)),
                    TextSpan(
                      text: 'Az átúsztatás idején a jelút „Automix · PCM”, előtte és utána újra bit-perfect. '
                          'DSD-nél és eltérő mintavételnél nincs átmenet, ahogy egy album egymást követő számainál sem.',
                    ),
                  ]),
                  style: VelaTypography.bodySm.copyWith(color: c.textSecondary),
                ),
              ),
            ),
          ]),
        ),
      ),
    );
  }
}

/// Az Automix kártyája a sor lapján (PlayMobQueue): ki/be, rövid összefoglalóval.
class AutomixCard extends ConsumerWidget {
  const AutomixCard({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final settings = ref.watch(automixSettingsProvider);
    final view = ref.watch(playerProvider.select((s) => s.automix));
    return GestureDetector(
      onTap: () => openAutomixPage(context),
      child: AnimatedContainer(
        duration: VelaMotion.base,
        padding: const EdgeInsets.fromLTRB(12, 8, 6, 8),
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(12),
          border: Border.all(color: settings.on ? c.brandAmber.withValues(alpha: 0.3) : const Color(0x14FFFFFF)),
          color: settings.on ? c.brandAmber.withValues(alpha: 0.07) : const Color(0x08FFFFFF),
        ),
        child: Row(children: [
          AutomixGlyph(size: 26, muted: !settings.on),
          const SizedBox(width: 10),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text('Automix', style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
              Text(settings.on ? automixSummary(settings, view) : 'Ki · minden váltás bit-perfect',
                  style: VelaTypography.meta.copyWith(fontSize: 11, color: c.textSecondary)),
            ]),
          ),
          Switch(value: settings.on, onChanged: ref.read(automixSettingsProvider.notifier).setOn),
        ]),
      ),
    );
  }
}

/// Egy átmenet sora két szám között a sor lapján.
class TransitionLine extends StatelessWidget {
  const TransitionLine(this.text, {super.key, this.active = false});
  final String text;
  final bool active;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Padding(
      padding: const EdgeInsets.fromLTRB(pageMargin + 56, 2, pageMargin, 4),
      child: Row(children: [
        AutomixGlyph(size: 13, muted: !active),
        const SizedBox(width: 8),
        Expanded(child: Text(text, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.mono.copyWith(fontSize: 11, color: active ? c.brandAmber : c.textMuted))),
      ]),
    );
  }
}
