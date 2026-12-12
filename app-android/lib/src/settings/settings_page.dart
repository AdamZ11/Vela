/// Beállítások: Lejátszás (bit-perfect USB DAC), Minőség (Wi-Fi-n, mobilneten), Fiók és
/// szerver (párosítás, kijelentkezés), Névjegy.
library;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../now/connect_sheet.dart';
import '../now/signal_sheet.dart' show outputChoiceLabel, showOutputSheet;
import '../platform.dart';
import '../start/qr_page.dart';
import 'automix_page.dart';
import '../widgets.dart';

/// Az app verziója (a pubspec-kel együtt frissül).
const appVersion = '0.1.0';

/// A Bit-perfect kapcsoló kikapcsolt állapota: a rendszer keverőjén át szól.
const mixerDeviceId = 'android:mixer';

class SettingsPage extends ConsumerWidget {
  const SettingsPage({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final session = ref.watch(sessionProvider).value;
    final output = ref.watch(outputSettingsProvider);
    final sdk = ref.watch(sdkIntProvider);
    final wifi = ref.watch(streamQualityProvider);
    final mobile = ref.watch(mobileQualityProvider);
    final online = ref.watch(connectionProvider).online;
    final info = ref.watch(serverInfoProvider).value;
    final supported = sdk >= bitPerfectMinSdk;
    final automix = ref.watch(automixSettingsProvider);
    final connect = ref.watch(connectProvider);
    return Scaffold(
      backgroundColor: Colors.transparent,
      body: PageGlow(
        color: const Color(0xFF4A4A5A),
        child: SafeArea(
          bottom: false,
          child: ListView(padding: const EdgeInsets.only(bottom: 40), children: [
            const BackRow(),
            Padding(
              padding: const EdgeInsets.fromLTRB(pageMargin, 0, pageMargin, 8),
              child: Text('Beállítások', style: VelaTypography.h1.copyWith(fontSize: 30, color: c.textPrimary)),
            ),
            const _Header('Lejátszás'),
            _Group(children: [
              _Row(
                icon: VelaIcons.usb,
                title: 'Bit-perfect USB DAC',
                subtitle: supported ? 'Android 14-től, kizárólagos módban.' : 'Ehhez Android 14 kell; most a rendszer keverője szól.',
                trailing: Switch(
                  value: supported && output.deviceId != mixerDeviceId,
                  onChanged: supported ? (on) => ref.read(outputSettingsProvider.notifier).setDevice(on ? null : mixerDeviceId) : null,
                ),
              ),
              _Row(
                icon: VelaIcons.speaker,
                title: 'Kimenet',
                subtitle: 'USB DAC, vezetékes, Bluetooth vagy a telefon hangszórója.',
                value: outputChoiceLabel(output.deviceId),
                onTap: () => showOutputSheet(context),
              ),
              const _Row(icon: VelaIcons.dac, title: 'Hangerő a DAC-on', subtitle: 'A jel érintetlen marad.', value: 'Mindig'),
              const _Row(icon: VelaIcons.music, title: 'Hézagmentes lejátszás', subtitle: 'Élő albumok, klasszikus tételek szünet nélkül.', value: 'Mindig'),
              _Row(
                icon: VelaIcons.radio,
                title: 'Automatikus folytatás',
                subtitle: 'A sor végén hasonló dalok jönnek a szerverről.',
                trailing: Switch(value: ref.watch(autoContinueProvider), onChanged: ref.read(autoContinueProvider.notifier).set),
              ),
              _Row(
                icon: VelaIcons.shuffle,
                leading: AutomixGlyph(size: 22, muted: !automix.on),
                title: 'Automix',
                subtitle: automixRowText(automix, ref.watch(playerProvider.select((s) => s.automix))),
                value: automix.on ? 'Be' : 'Ki',
                onTap: () => openAutomixPage(context),
              ),
              if (connect.status != ConnectStatus.offline)
                _Row(
                  icon: VelaIcons.speaker,
                  leading: ConnectGlyph(size: 22, muted: !connect.online),
                  title: 'Vela Connect',
                  subtitle: connect.online ? 'Lejátszás itt: ${playingOnLabel(connect) ?? ''}' : 'Ki van kapcsolva a szerveren',
                  value: connect.online ? '${connect.othersOnline} másik eszköz' : null,
                  onTap: connect.online ? () => showConnectSheet(context) : null,
                ),
            ]),
            const _Header('Minőség'),
            _Group(children: [
              _Row(
                icon: VelaIcons.wifi,
                title: 'Wi-Fi-n',
                value: wifi.label,
                onTap: () => _qualitySheet(context, ref, wifi: true),
              ),
              _Row(
                icon: VelaIcons.phone,
                title: 'Mobilneten',
                value: mobile.label,
                onTap: () => _qualitySheet(context, ref, wifi: false),
              ),
            ]),
            const _Header('Fiók és szerver'),
            _Group(children: [
              if (session is LoggedIn)
                _Row(
                  icon: VelaIcons.server,
                  title: session.serverName,
                  subtitleWidget: Row(children: [
                    StatusDot(color: online ? c.statusSuccess : c.statusDanger, size: 7),
                    const SizedBox(width: 6),
                    Flexible(
                      child: Text(
                        '${online ? 'online' : 'nem érhető el'} · ${session.user.shownName} · ${session.user.role == Role.admin ? 'adminisztrátor' : 'hallgató'}',
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: VelaTypography.bodySm.copyWith(color: c.textSecondary),
                      ),
                    ),
                  ]),
                ),
              _Row(icon: VelaIcons.key, title: 'Jelszócsere', onTap: () => showPasswordDialog(context)),
              _Row(
                icon: VelaIcons.qr,
                title: 'Másik eszköz párosítása',
                subtitle: 'Windows gép beléptetése QR-kóddal',
                onTap: () => Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => const QrPage.approve())),
              ),
              _Row(
                icon: VelaIcons.logout,
                title: 'Kijelentkezés',
                color: c.statusDanger,
                onTap: () async {
                  final ok = await showDialog<bool>(
                    context: context,
                    builder: (context) => AlertDialog(
                      backgroundColor: const Color(0xFF17171C),
                      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(24)),
                      title: const Text('Kijelentkezés'),
                      content: const Text('A telefon kilép a szerverről; a lejátszás leáll.'),
                      actions: [
                        TextButton(onPressed: () => Navigator.of(context).pop(false), child: const Text('Mégse')),
                        FilledButton(
                          onPressed: () => Navigator.of(context).pop(true),
                          style: FilledButton.styleFrom(backgroundColor: c.statusDanger, foregroundColor: Colors.white, shape: const StadiumBorder()),
                          child: const Text('Kijelentkezés'),
                        ),
                      ],
                    ),
                  );
                  if (ok != true) return;
                  if (context.mounted) Navigator.of(context).popUntil((r) => r.isFirst);
                  await ref.read(sessionProvider.notifier).logout();
                },
              ),
            ]),
            const _Header('Névjegy'),
            _Group(children: [
              _Row(icon: VelaIcons.info, title: 'Vela', value: appVersion),
              if (info != null) _Row(icon: VelaIcons.server, title: 'Szerver', value: info.version),
              if (info != null)
                _Row(
                  icon: VelaIcons.disc,
                  title: 'Zenetár',
                  value: '${info.library.albums} album · ${info.library.tracks} szám',
                ),
            ]),
          ]),
        ),
      ),
    );
  }

  Future<void> _qualitySheet(BuildContext context, WidgetRef ref, {required bool wifi}) async {
    final provider = wifi ? streamQualityProvider : mobileQualityProvider;
    final current = ref.read(provider);
    final chosen = await showVelaSheet<StreamQuality>(context, builder: (context) => _QualitySheet(wifi: wifi, current: current));
    if (chosen != null) await ref.read(provider.notifier).set(chosen);
  }
}

class _QualitySheet extends StatelessWidget {
  const _QualitySheet({required this.wifi, required this.current});
  final bool wifi;
  final StreamQuality current;

  static String _detail(StreamQuality q, bool wifi) => switch (q) {
        StreamQuality.original => 'Ahogy a szerveren van · akár 20–80 MB/perc${wifi ? ' · alapértelmezett' : ''}',
        StreamQuality.flac => 'Veszteségmentes · kb. 6 MB/perc${wifi ? '' : ' · alapértelmezett'}',
        StreamQuality.opus256 => 'Alig hallható különbség · kb. 2 MB/perc',
        StreamQuality.opus128 => 'Takarékos · kb. 1 MB/perc',
      };

  static String _name(StreamQuality q) => switch (q) {
        StreamQuality.original => 'Eredeti fájl',
        StreamQuality.flac => 'FLAC 16/48',
        StreamQuality.opus256 => 'Opus 256 kbps',
        StreamQuality.opus128 => 'Opus 128 kbps',
      };

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return SingleChildScrollView(
      child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(pageMargin, 0, pageMargin, 4),
          child: Text(wifi ? 'Minőség Wi-Fi-n' : 'Minőség mobilneten', style: VelaTypography.title.copyWith(fontSize: 20, color: c.textPrimary)),
        ),
        Padding(
          padding: const EdgeInsets.fromLTRB(pageMargin, 0, pageMargin, 10),
          child: Text(wifi ? 'Otthon az eredeti fájl a legjobb: semmi sem változik rajta.' : 'Wi-Fi-n alapból az eredeti fájl szól.',
              style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
        ),
        for (final q in StreamQuality.values)
          InkWell(
            onTap: () => Navigator.of(context).pop(q),
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: pageMargin, vertical: 12),
              child: Row(children: [
                Container(
                  width: 22,
                  height: 22,
                  decoration: BoxDecoration(
                    shape: BoxShape.circle,
                    border: Border.all(color: q == current ? c.actionAccent : c.textMuted, width: q == current ? 6 : 1.5),
                  ),
                ),
                const SizedBox(width: 16),
                Expanded(
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Text(_name(q), style: VelaTypography.bodyLg.copyWith(fontWeight: FontWeight.w500, color: c.textPrimary)),
                    Text(_detail(q, wifi), style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
                  ]),
                ),
              ]),
            ),
          ),
        Padding(
          padding: const EdgeInsets.fromLTRB(pageMargin, 10, pageMargin, 16),
          child: Text(
            'A DSD fájlok átkódoláskor PCM-re alakítva mennek. A minőség a lejátszósávban mindig látszik.',
            style: VelaTypography.bodySm.copyWith(color: c.textMuted),
          ),
        ),
      ]),
    );
  }
}

class _Header extends StatelessWidget {
  const _Header(this.text);
  final String text;

  @override
  Widget build(BuildContext context) => SmallCaps(text, padding: const EdgeInsets.fromLTRB(pageMargin + 4, 24, pageMargin, 8));
}

class _Group extends StatelessWidget {
  const _Group({required this.children});
  final List<Widget> children;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.symmetric(horizontal: pageMargin - 8),
        child: GlassPanel(
          radius: 18,
          padding: EdgeInsets.zero,
          child: Column(children: [
            for (var i = 0; i < children.length; i++) ...[
              if (i > 0) const Divider(height: 1, thickness: 1, indent: 56, color: Color(0x12FFFFFF)),
              children[i],
            ],
          ]),
        ),
      );
}

class _Row extends StatelessWidget {
  const _Row({required this.icon, required this.title, this.subtitle, this.subtitleWidget, this.value, this.trailing, this.onTap, this.color, this.leading});
  final VelaIcons icon;

  /// Az ikon helyett (pl. az Automix jele).
  final Widget? leading;
  final String title;
  final String? subtitle;
  final Widget? subtitleWidget;
  final String? value;
  final Widget? trailing;
  final VoidCallback? onTap;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return InkWell(
      onTap: onTap,
      borderRadius: BorderRadius.circular(18),
      child: ConstrainedBox(
        constraints: const BoxConstraints(minHeight: 58),
        child: Padding(
          padding: const EdgeInsets.fromLTRB(16, 10, 12, 10),
          child: Row(children: [
            SizedBox(width: 22, child: leading ?? VelaSvgIcon(icon, size: 20, color: color ?? c.textSecondary)),
            const SizedBox(width: 18),
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
                Text(title, style: VelaTypography.bodyLg.copyWith(color: color ?? c.textPrimary)),
                if (subtitle != null) Text(subtitle!, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
                ?subtitleWidget,
              ]),
            ),
            if (value != null) ...[
              const SizedBox(width: 10),
              Text(value!, style: VelaTypography.body.copyWith(color: c.textSecondary)),
            ],
            if (onTap != null && trailing == null && color == null) ...[
              const SizedBox(width: 4),
              VelaSvgIcon(VelaIcons.chevronRight, size: 18, color: c.textMuted),
            ],
            ?trailing,
          ]),
        ),
      ),
    );
  }
}
