import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart' as api;
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../library/track_menu.dart';

/// A Connect eszközgombja a lejátszósávon: hol szól a zene („Nappali PC”). Kattintásra
/// lenyíló panel a felhasználó eszközeivel; távvezérléskor borostyán.
class ConnectPill extends ConsumerStatefulWidget {
  const ConnectPill({super.key});

  @override
  ConsumerState<ConnectPill> createState() => _ConnectPillState();
}

class _ConnectPillState extends ConsumerState<ConnectPill> {
  final _menu = MenuController();
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final s = ref.watch(connectProvider);
    final label = playingOnLabel(s);
    if (label == null) return const SizedBox();
    final remote = s.target != null;
    // Itt szól: csak a jel (a jelút-chip mellett kevés a hely); távvezérléskor a szóló eszköz neve is.
    final pill = AnimatedContainer(
      duration: VelaMotion.base,
      height: 30,
      constraints: BoxConstraints(minWidth: 30, maxWidth: remote ? 130 : 30),
      padding: remote ? const EdgeInsets.fromLTRB(8, 0, 12, 0) : EdgeInsets.zero,
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(999),
        border: Border.all(color: remote ? c.brandAmber.withValues(alpha: 0.5) : c.borderDefault),
        color: remote ? c.brandAmber.withValues(alpha: _hover ? 0.16 : 0.1) : (_hover ? const Color(0x0FFFFFFF) : Colors.transparent),
      ),
      child: Row(mainAxisSize: MainAxisSize.min, mainAxisAlignment: MainAxisAlignment.center, children: [
        ConnectGlyph(size: 18, pulse: s.pending != null),
        if (remote) ...[
        const SizedBox(width: 6),
        Flexible(
          child: AnimatedSwitcher(
            duration: const Duration(milliseconds: 220),
            child: Text(
              label,
              key: ValueKey(label),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: VelaTypography.meta.copyWith(fontSize: 12, fontWeight: FontWeight.w500, color: c.brandAmber),
            ),
          ),
        ),
        ],
      ]),
    );
    return MenuAnchor(
      controller: _menu,
      style: velaMenuStyle(context),
      consumeOutsideTap: true,
      onClose: ref.read(connectProvider.notifier).clearFailure,
      alignmentOffset: const Offset(-220, 8),
      menuChildren: const [ConnectPanel()],
      child: Tooltip(
        message: remote ? 'Itt szól: $label · ez a gép távirányító' : 'Lejátszás itt: $label',
        waitDuration: const Duration(milliseconds: 500),
        child: Semantics(
          button: true,
          label: 'Lejátszás eszközön: $label',
          child: MouseRegion(
            cursor: SystemMouseCursors.click,
            onEnter: (_) => setState(() => _hover = true),
            onExit: (_) => setState(() => _hover = false),
            child: GestureDetector(onTap: () => _menu.isOpen ? _menu.close() : _menu.open(), child: pill),
          ),
        ),
      ),
    );
  }
}

/// A Connect panel: „Lejátszás itt”, a felhasználó eszközei, alul a tudnivaló.
class ConnectPanel extends ConsumerWidget {
  const ConnectPanel({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final s = ref.watch(connectProvider);
    final playing = ref.watch(playerProvider.select((p) => p.playing));
    final connect = ref.read(connectProvider.notifier);
    // Hol van most a lejátszás: a vezérelt eszközön, vagy itt.
    final here = s.target ?? s.self;
    return SizedBox(
      width: 380,
      child: Padding(
        padding: const EdgeInsets.fromLTRB(12, 12, 12, 10),
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(4, 0, 4, 10),
            child: Row(children: [
              const ConnectGlyph(size: 26),
              const SizedBox(width: 10),
              Expanded(
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Text('Lejátszás itt', style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
                  Text(connectHeader(s), style: VelaTypography.meta.copyWith(color: c.textMuted)),
                ]),
              ),
            ]),
          ),
          for (final d in s.devices)
            Padding(
              padding: const EdgeInsets.only(bottom: 4),
              child: ConnectDeviceTile(
                icon: d.platform == api.DevicePlatform.android ? VelaIcons.phone : VelaIcons.monitor,
                name: connectDeviceName(d, self: s.self),
                subtitle: connectDeviceSubtitle(d, self: s.self),
                selected: d.id == here && s.pending == null,
                playing: d.id == here && playing,
                offline: !d.online,
                pending: s.pending == d.id,
                failure: s.failure?.device == d.id ? s.failure!.message : null,
                failureSerial: s.failure?.device == d.id ? s.failure!.serial : 0,
                onTap: () => connect.select(d.id),
              ),
            ),
          const SizedBox(height: 6),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 4),
            child: Text(
              'A zene közvetlenül a szerverről szól a kiválasztott eszközön, ez a gép csak távirányító. A hangerőt a DAC kezeli.',
              style: VelaTypography.meta.copyWith(color: c.textMuted, height: 1.4),
            ),
          ),
        ]),
      ),
    );
  }
}

/// A sáv a lejátszósáv fölött, ha a zene egy másik eszközön szól.
class RemoteBanner extends ConsumerWidget {
  const RemoteBanner({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final remote = ref.watch(playerProvider.select((p) => p.remote));
    final s = ref.watch(connectProvider);
    return AnimatedSize(
      duration: VelaMotion.base,
      curve: VelaMotion.standard,
      child: remote == null
          ? const SizedBox(width: double.infinity)
          : Container(
              margin: const EdgeInsets.only(bottom: VelaSpace.s2),
              padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s4, vertical: 8),
              decoration: BoxDecoration(
                borderRadius: BorderRadius.circular(VelaRadius.card),
                color: c.brandAmber.withValues(alpha: 0.08),
                border: Border.all(color: c.brandAmber.withValues(alpha: 0.3)),
              ),
              child: Row(children: [
                ConnectGlyph(size: 18, pulse: s.pending != null),
                const SizedBox(width: 10),
                Expanded(
                  child: Text(
                    'Most itt szól: ${remote.name} · ez a gép távirányítóként működik.',
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: VelaTypography.bodySm.copyWith(color: c.brandAmber),
                  ),
                ),
                if (s.self != null)
                  TextButton(
                    onPressed: () => ref.read(connectProvider.notifier).select(s.self!),
                    child: Text('Lejátszás ide', style: VelaTypography.bodySm.copyWith(color: c.brandAmber, fontWeight: FontWeight.w600)),
                  ),
              ]),
            ),
    );
  }
}

/// A Connect értesítései (átadás, átvétel) felugró üzenetként.
void listenConnect(WidgetRef ref) {
  ref.listen(connectProvider, (prev, next) {
    if (prev == null) return;
    final toast = ref.read(toastProvider.notifier);
    if (next.target != null && next.target != prev.target && next.pending == null) {
      final name = next.device(next.target)?.name ?? '';
      toast.show('Most itt szól: $name', detail: 'Ez a gép távirányítóként működik');
    } else if (prev.pending == next.self && next.self != null && next.pending == null && next.target == null && next.failure == null) {
      toast.show('Most ezen a gépen szól', detail: 'Ugyanonnan folytatódik');
    }
  });
}
