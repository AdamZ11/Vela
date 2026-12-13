import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart' as api;
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../widgets.dart';

/// A Connect eszközválasztó (alsó lap): „Lejátszás itt”, a felhasználó eszközei.
Future<void> showConnectSheet(BuildContext context) {
  final container = ProviderScope.containerOf(context, listen: false);
  return showVelaSheet<void>(context, builder: (_) => const ConnectSheet())
      .whenComplete(() => container.read(connectProvider.notifier).clearFailure());
}

class ConnectSheet extends ConsumerWidget {
  const ConnectSheet({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final s = ref.watch(connectProvider);
    final playing = ref.watch(playerProvider.select((p) => p.playing));
    final connect = ref.read(connectProvider.notifier);
    final here = s.target ?? s.self;
    return SafeArea(
      top: false,
      child: Padding(
        padding: const EdgeInsets.fromLTRB(16, 10, 16, 16),
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Center(
            child: Container(width: 36, height: 4, decoration: BoxDecoration(color: const Color(0x33FFFFFF), borderRadius: BorderRadius.circular(2))),
          ),
          const SizedBox(height: 16),
          Row(children: [
            const ConnectGlyph(size: 28),
            const SizedBox(width: 12),
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text('Lejátszás itt', style: VelaTypography.h2.copyWith(fontSize: 20, color: c.textPrimary)),
                Text(
                  s.online ? connectHeader(s) : (s.status == ConnectStatus.disabled ? 'A Vela Connect ki van kapcsolva a szerveren' : 'Kapcsolódás a szerverhez…'),
                  style: VelaTypography.bodySm.copyWith(color: c.textMuted),
                ),
              ]),
            ),
          ]),
          const SizedBox(height: 14),
          for (final d in s.devices)
            Padding(
              padding: const EdgeInsets.only(bottom: 6),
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
          const SizedBox(height: 8),
          Text(
            'A zene közvetlenül a szerverről szól a kiválasztott eszközön, a telefon csak távirányító. A hangerőt a DAC kezeli.',
            style: VelaTypography.bodySm.copyWith(color: c.textMuted, height: 1.45),
          ),
        ]),
      ),
    );
  }
}

/// A Connect jele gombként (a teljes lejátszóban és a mini lejátszón); távvezérléskor
/// borostyán kerettel.
class ConnectButton extends ConsumerWidget {
  const ConnectButton({super.key, this.size = 22});
  final double size;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final s = ref.watch(connectProvider);
    if (!s.online || s.devices.length < 2) return const SizedBox();
    final remote = s.target != null;
    return Tooltip(
      message: 'Lejátszás itt: ${playingOnLabel(s) ?? ''}',
      child: Semantics(
        button: true,
        label: 'Eszköz választása',
        child: InkResponse(
          radius: 24,
          onTap: () => showConnectSheet(context),
          child: Container(
            width: 44,
            height: 44,
            alignment: Alignment.center,
            decoration: remote ? BoxDecoration(shape: BoxShape.circle, border: Border.all(color: c.brandAmber.withValues(alpha: 0.5))) : null,
            child: ConnectGlyph(size: size, pulse: s.pending != null),
          ),
        ),
      ),
    );
  }
}
