/// A frissítő felülete: jelzés a felső sávban, a „Mi újság?” ablak (a telepítő „Frissítés”
/// képernyőjének mintájára) és a beállítások „Frissítés” része.
library;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:url_launcher/url_launcher.dart';
import 'package:vela_ui/vela_ui.dart';

import '../library/playlist_widgets.dart' show DialogButton, showGlassDialog;
import '../setup/installer.dart' show formatSize;
import '../version.dart';
import 'update.dart';

/// A felső sáv jelzése: csak akkor látszik, ha van újabb Vela (vagy épp töltődik, vár).
class UpdatePill extends ConsumerStatefulWidget {
  const UpdatePill({super.key});

  @override
  ConsumerState<UpdatePill> createState() => _UpdatePillState();
}

class _UpdatePillState extends ConsumerState<UpdatePill> {
  var _hover = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final s = ref.watch(updateProvider);
    final release = s.release;
    if (!s.pending || release == null) return const SizedBox();
    final label = switch (s.status) {
      UpdateStatus.downloading => 'Letöltés ${(s.progress * 100).floor()}%',
      UpdateStatus.waiting => 'Frissítés a dal végén',
      UpdateStatus.starting => 'Frissítés…',
      UpdateStatus.failed => 'Frissítés: hiba',
      _ => 'Új verzió: ${release.version}',
    };
    return Padding(
      padding: const EdgeInsets.only(right: VelaSpace.s3),
      child: Tooltip(
        message: 'Vela ${release.version} elérhető (most: $velaVersion)',
        waitDuration: const Duration(milliseconds: 500),
        child: Semantics(
          button: true,
          label: label,
          excludeSemantics: true,
          child: MouseRegion(
            cursor: SystemMouseCursors.click,
            onEnter: (_) => setState(() => _hover = true),
            onExit: (_) => setState(() => _hover = false),
            child: GestureDetector(
              onTap: () => showUpdateDialog(context),
              child: AnimatedContainer(
                duration: VelaMotion.base,
                height: 32,
                padding: const EdgeInsets.fromLTRB(10, 0, 14, 0),
                decoration: BoxDecoration(
                  borderRadius: BorderRadius.circular(999),
                  border: Border.all(color: c.brandAmber.withValues(alpha: 0.5)),
                  color: c.brandAmber.withValues(alpha: _hover ? 0.16 : 0.1),
                ),
                child: Row(mainAxisSize: MainAxisSize.min, children: [
                  if (s.status case UpdateStatus.downloading || UpdateStatus.starting)
                    LoadingArc(size: 14, color: c.brandAmber, stroke: 1.8)
                  else
                    VelaSvgIcon(s.status == UpdateStatus.failed ? VelaIcons.warning : VelaIcons.sparkle, size: 15, color: c.brandAmber),
                  const SizedBox(width: 6),
                  Text(label, style: VelaTypography.meta.copyWith(fontWeight: FontWeight.w600, color: c.brandAmber)),
                ]),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// A „Mi újság?” ablak: az új verzió, a kiadás megjegyzései, letöltés haladással.
Future<void> showUpdateDialog(BuildContext context) => showGlassDialog<void>(context, const _UpdateDialog());

class _UpdateDialog extends ConsumerWidget {
  const _UpdateDialog();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final s = ref.watch(updateProvider);
    final ctl = ref.read(updateProvider.notifier);
    final installed = ref.watch(installInfoProvider) != null;
    final release = s.release;
    void close() => Navigator.of(context).pop();
    if (release == null) {
      return Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
        Text('Frissítés', style: VelaTypography.title.copyWith(color: c.textPrimary)),
        const SizedBox(height: VelaSpace.s2),
        Text('Ez a legújabb Vela ($velaVersion).', style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
        const SizedBox(height: VelaSpace.s5),
        Align(alignment: Alignment.centerRight, child: DialogButton(label: 'Bezárás', primary: true, onPressed: close)),
      ]);
    }
    final notes = releaseHighlights(release.notes);
    final playing = ctl.playingHere;
    final date = release.published?.toLocal();
    final buttons = <Widget>[
      if (!installed) ...[
        DialogButton(label: 'Bezárás', onPressed: close),
        DialogButton(label: 'Megnyitás a GitHubon', primary: true, onPressed: () => launchUrl(release.page)),
      ] else
        ...switch (s.status) {
          UpdateStatus.downloading => [DialogButton(label: 'Mégse', onPressed: ctl.cancel)],
          UpdateStatus.waiting => [
              DialogButton(label: 'Mégse', onPressed: ctl.cancel),
              DialogButton(label: 'Frissítés most', primary: true, onPressed: () => ctl.install()),
            ],
          UpdateStatus.starting => [const DialogButton(label: 'Indul…', primary: true, busy: true)],
          UpdateStatus.failed => [
              DialogButton(label: 'Bezárás', onPressed: close),
              DialogButton(label: 'Újra', primary: true, onPressed: () => ctl.install(atTrackEnd: playing)),
            ],
          _ => [
              DialogButton(label: 'Később', onPressed: close),
              if (playing) DialogButton(label: 'Most', onPressed: () => ctl.install()),
              DialogButton(label: playing ? 'Frissítés a dal végén' : 'Frissítés most', primary: true, onPressed: () => ctl.install(atTrackEnd: playing)),
            ],
        },
    ];
    return Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
      Text('ÚJ VERZIÓ', style: VelaTypography.mono.copyWith(fontSize: 11, letterSpacing: 1, color: c.brandAmber)),
      const SizedBox(height: 2),
      Text('${release.version}', style: VelaTypography.mono.copyWith(fontSize: 34, letterSpacing: -1.2, height: 1.15, color: c.textPrimary)),
      Text(
        [
          'jelenlegi: $velaVersion',
          if (release.size > 0) formatSize(release.size),
          if (date != null) '${date.year}. ${_two(date.month)}. ${_two(date.day)}.',
        ].join(' · '),
        style: VelaTypography.mono.copyWith(fontSize: 11.5, color: c.textSecondary),
      ),
      const SizedBox(height: VelaSpace.s5),
      Text('Mi újság?', style: VelaTypography.titleSm.copyWith(color: c.textPrimary)),
      const SizedBox(height: VelaSpace.s2),
      if (notes.isEmpty)
        Text('A részletek a kiadás oldalán.', style: VelaTypography.bodySm.copyWith(color: c.textSecondary))
      else
        ConstrainedBox(
          constraints: const BoxConstraints(maxHeight: 220),
          child: SingleChildScrollView(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              for (final n in notes)
                Padding(
                  padding: const EdgeInsets.only(bottom: 7),
                  child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Container(
                      width: 6,
                      height: 6,
                      margin: const EdgeInsets.only(top: 7, right: 10),
                      decoration: BoxDecoration(shape: BoxShape.circle, color: c.brandAmber),
                    ),
                    Expanded(child: Text(n, style: VelaTypography.bodySm.copyWith(color: c.textPrimary))),
                  ]),
                ),
            ]),
          ),
        ),
      const SizedBox(height: VelaSpace.s2),
      _Link(label: 'A kiadás oldala', onTap: () => launchUrl(release.page)),
      if (installed) ...[
        const SizedBox(height: VelaSpace.s4),
        _ProgressLine(value: switch (s.status) {
          UpdateStatus.downloading => s.progress,
          UpdateStatus.waiting || UpdateStatus.starting => 1,
          _ => 0,
        }),
        const SizedBox(height: 6),
        Text(
          switch (s.status) {
            UpdateStatus.downloading => 'Letöltés: ${formatSize((s.progress * release.size).round())} / ${formatSize(release.size)}',
            UpdateStatus.waiting => 'Letöltve, ellenőrizve (SHA-256 rendben). A dal végén frissül.',
            UpdateStatus.starting => 'Letöltve, ellenőrizve. Indul a telepítő…',
            UpdateStatus.failed => s.error ?? 'Nem sikerült.',
            _ => 'A telepítő a GitHubról jön; indítás előtt ellenőrizzük.',
          },
          style: VelaTypography.mono.copyWith(fontSize: 11.5, color: s.status == UpdateStatus.failed ? c.statusDanger : c.textSecondary),
        ),
      ] else ...[
        const SizedBox(height: VelaSpace.s4),
        Text(
          'Ez a Vela nem a telepítővel került fel (fejlesztői vagy hordozható példány), ezért magától nem frissül. A telepítőt a kiadás oldaláról töltheted le.',
          style: VelaTypography.meta.copyWith(color: c.textSecondary),
        ),
      ],
      const SizedBox(height: VelaSpace.s5),
      Row(mainAxisAlignment: MainAxisAlignment.end, children: [
        for (final (i, b) in buttons.indexed) ...[if (i > 0) const SizedBox(width: VelaSpace.s2), b],
      ]),
    ]);
  }
}

String _two(int n) => n.toString().padLeft(2, '0');

/// A kiadás megjegyzéseinek pontjai (Markdown-lista elemei), jelölők nélkül; ha nincs lista,
/// a nem üres sorok. Legfeljebb 8.
List<String> releaseHighlights(String markdown) {
  String clean(String s) => s.replaceAll(RegExp(r'\*\*|__|`'), '').replaceAllMapped(RegExp(r'\[([^\]]+)\]\([^)]*\)'), (m) => m[1]!).trim();
  final lines = markdown.split(RegExp(r'\r?\n')).map((l) => l.trim()).where((l) => l.isNotEmpty).toList();
  final items = [
    for (final l in lines)
      if (RegExp(r'^[-*+] ').hasMatch(l)) clean(l.substring(2)),
  ];
  final picked = items.isNotEmpty ? items : [for (final l in lines) if (!l.startsWith('#')) clean(l)];
  return picked.where((l) => l.isNotEmpty).take(8).toList();
}

class _ProgressLine extends StatelessWidget {
  const _ProgressLine({required this.value});
  final double value;

  @override
  Widget build(BuildContext context) => ClipRRect(
        borderRadius: BorderRadius.circular(2),
        child: SizedBox(
          height: 4,
          child: Stack(fit: StackFit.expand, children: [
            const ColoredBox(color: Color(0xFF2E2E33)),
            FractionallySizedBox(
              alignment: Alignment.centerLeft,
              widthFactor: value.clamp(0.0, 1.0),
              child: const DecoratedBox(
                decoration: BoxDecoration(
                  gradient: LinearGradient(colors: [Color(0xFFF0C46A), Color(0xFFF5906B), Color(0xFFEC6F9B), Color(0xFFA78BFA)], stops: [0, 0.35, 0.7, 1]),
                ),
              ),
            ),
          ]),
        ),
      );
}

class _Link extends StatelessWidget {
  const _Link({required this.label, required this.onTap});
  final String label;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => MouseRegion(
        cursor: SystemMouseCursors.click,
        child: Semantics(
          link: true,
          child: GestureDetector(
            onTap: onTap,
            child: Text(
              label,
              style: VelaTypography.meta.copyWith(color: context.vela.brandAmber, decoration: TextDecoration.underline, decorationColor: context.vela.brandAmber),
            ),
          ),
        ),
      );
}

/// A beállítások „Frissítés” része: verzió, állapot, keresés és automatikus keresés.
class UpdateSettings extends ConsumerWidget {
  const UpdateSettings({super.key, required this.group, required this.row, required this.button});

  /// A beállítások oldal saját építőkockái (csoport, sor, gomb), hogy ugyanúgy nézzen ki.
  final Widget Function(String title, List<Widget> children) group;
  final Widget Function({required String title, String? text, Widget? trailing}) row;
  final Widget Function({required String label, VoidCallback? onPressed}) button;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final s = ref.watch(updateProvider);
    final ctl = ref.read(updateProvider.notifier);
    final auto = ref.watch(autoUpdateProvider);
    final info = ref.watch(installInfoProvider);
    final checked = s.checkedAt;
    final when = checked == null ? '' : ' (${_two(checked.hour)}:${_two(checked.minute)})';
    final status = switch (s.status) {
      UpdateStatus.idle => s.error == null ? 'Még nem kerestünk újabbat.' : 'Az automatikus keresés nem sikerült$when: ${s.error}',
      UpdateStatus.checking => 'Keresés…',
      UpdateStatus.upToDate => 'Ez a legújabb$when.',
      UpdateStatus.available => 'Elérhető: Vela ${s.release?.version}.',
      UpdateStatus.downloading => 'Letöltés: ${(s.progress * 100).floor()}%',
      UpdateStatus.waiting => 'Letöltve: a szóló dal végén frissül.',
      UpdateStatus.starting => 'Indul a telepítő…',
      UpdateStatus.failed => s.error ?? 'Nem sikerült.',
    };
    return group('Frissítés', [
      row(
        title: 'Vela $velaVersion',
        text: info == null ? 'Nem a telepítővel került fel: magától nem frissül.' : 'Telepítve ebbe a mappába, magától frissülhet.',
      ),
      row(
        title: 'Állapot',
        text: status,
        trailing: s.release != null && s.status != UpdateStatus.checking
            ? button(label: 'Részletek', onPressed: () => showUpdateDialog(context))
            : button(label: s.status == UpdateStatus.checking ? 'Keresés…' : 'Frissítések keresése', onPressed: s.status == UpdateStatus.checking ? null : () => ctl.check(manual: true)),
      ),
      row(
        title: 'Automatikus keresés',
        text: 'Indításkor, legfeljebb 12 óránként.',
        trailing: VelaToggle(on: auto, label: auto ? 'Automatikus keresés kikapcsolása' : 'Automatikus keresés bekapcsolása', onChanged: ref.read(autoUpdateProvider.notifier).set),
      ),
      Padding(
        padding: const EdgeInsets.symmetric(vertical: VelaSpace.s3),
        child: Text(
          'A frissítések a GitHub-kiadásokból jönnek ($velaRepository). A letöltött telepítő SHA-256-ját indítás előtt ellenőrizzük.',
          style: VelaTypography.meta.copyWith(color: c.textMuted),
        ),
      ),
    ]);
  }
}
