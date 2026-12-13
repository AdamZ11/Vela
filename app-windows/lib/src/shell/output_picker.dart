import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

import '../library/playlist_widgets.dart' show DialogButton, showGlassDialog;
import '../now_playing/top_bar.dart' show shortDeviceName;

/// A kimenetválasztó menü (lejátszósáv és Most szól): a felismert DAC arany kártyán a lista
/// tetején, alatta a többi eszköz a fajtája ikonjával, majd az ASIO és a szüneti megtartás.
class OutputMenu extends ConsumerWidget {
  const OutputMenu({super.key, required this.builder});

  /// A gomb; a [MenuController]-rel nyitja a menüt.
  final Widget Function(BuildContext context, MenuController controller) builder;

  static const holds = <(String, HoldPolicy)>[
    ('Azonnal elengedi', HoldPolicy.releaseImmediately()),
    ('30 másodpercig', HoldPolicy.forDuration(Duration(seconds: 30))),
    ('5 percig', HoldPolicy.forDuration(Duration(minutes: 5))),
    ('Amíg a Vela fut', HoldPolicy.forever()),
  ];

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final settings = ref.watch(outputSettingsProvider);
    final devices = ref.watch(devicesProvider);
    final notifier = ref.read(outputSettingsProvider.notifier);
    final wasapi = devices.value?.where((d) => !d.asio).toList() ?? const <AudioDevice>[];
    final profiles = {for (final d in wasapi) d.id: ref.watch(deviceProfileProvider(d.id)).value};
    final dacs = wasapi.where((d) => profiles[d.id]?.dac ?? false).toList();
    final others = wasapi.where((d) => !(profiles[d.id]?.dac ?? false)).toList();

    return MenuAnchor(
      style: outputMenuStyle(context),
      alignmentOffset: const Offset(0, VelaSpace.s2),
      onOpen: () => ref.invalidate(devicesProvider),
      menuChildren: [
        outputMenuHeader(context, 'Kimenet'),
        ...switch (devices) {
          AsyncData(:final value) => [
              for (final d in dacs)
                _DacCard(device: d, profile: profiles[d.id]!, checked: d.id == settings.deviceId, onPressed: () => notifier.setDevice(d.id)),
              outputMenuItem(context,
                  label: 'A Windows alapértelmezettje', checked: settings.deviceId == null, onPressed: () => notifier.setDevice(null)),
              for (final d in others)
                outputMenuItem(context,
                    label: shortDeviceName(d.name),
                    icon: kindIcon(profiles[d.id]?.kind),
                    hint: deviceHint(profiles[d.id], isDefault: d.isDefault),
                    dim: profiles[d.id]?.kind == 'virtual',
                    checked: d.id == settings.deviceId,
                    onPressed: () => notifier.setDevice(d.id)),
              if (value.any((d) => d.asio)) ...[
                const Divider(),
                outputMenuHeader(context, 'ASIO'),
                for (final d in value.where((d) => d.asio))
                  outputMenuItem(context, label: d.name, icon: VelaIcons.dac, checked: d.id == settings.deviceId, onPressed: () => notifier.setDevice(d.id)),
              ],
            ],
          AsyncError(:final error) => [outputMenuItem(context, label: 'Az eszközök nem olvashatók: $error')],
          _ => [outputMenuItem(context, label: 'Eszközök keresése…')],
        },
        const Divider(),
        outputMenuHeader(context, 'DAC megtartása szünetben'),
        for (final (text, hold) in holds)
          outputMenuItem(context, label: text, checked: settings.hold == hold, onPressed: () => notifier.setHold(hold)),
      ],
      builder: (context, controller, _) => builder(context, controller),
    );
  }
}

/// A választott kimenet neve a gombra (megnyitva a ténylegesen szóló eszközé).
String outputName(WidgetRef ref) {
  final settings = ref.watch(outputSettingsProvider);
  final (device, open) = ref.watch(playerProvider.select((s) => (s.device, s.deviceOpen)));
  final chosen = ref.watch(devicesProvider).value?.where((d) => d.id == settings.deviceId).firstOrNull;
  return open && device != null
      ? shortDeviceName(device)
      : chosen != null
          ? shortDeviceName(chosen.name)
          : 'Alapértelmezett kimenet';
}

/// A választott kimenet felismert DAC-e (a gomb ikonjának színéhez).
bool outputIsDac(WidgetRef ref) {
  final id = ref.watch(outputSettingsProvider.select((s) => s.deviceId));
  if (id == null) return false;
  return ref.watch(deviceProfileProvider(id)).value?.dac ?? false;
}

VelaIcons kindIcon(String? kind) => switch (kind) {
      'display' => VelaIcons.monitor,
      'spdif' => VelaIcons.disc,
      'bluetooth' => VelaIcons.bluetooth,
      'virtual' => VelaIcons.wifi,
      'usb' || 'asio' => VelaIcons.dac,
      _ => VelaIcons.speaker,
    };

/// Rövid megjegyzés egy nem-DAC eszközhöz: a csúcsformátum, vagy hogy csak 48 kHz-et fogad.
String? deviceHint(DeviceProfile? p, {bool isDefault = false}) {
  final parts = <String>[
    if (p?.kind == 'virtual') 'virtuális'
    else if (p != null && p.maxRate == null) 'csak megosztott mód'
    else if (p?.maxRate case final r?) r <= 48000 ? 'csak ${formatRate(r)}' : '${formatRate(r)}-ig',
    if (isDefault) 'alapértelmezett',
  ];
  return parts.isEmpty ? null : parts.join(' · ');
}

String formatRate(int hz) {
  final k = hz / 1000;
  return '${k == k.roundToDouble() ? k.round() : k.toStringAsFixed(1).replaceAll('.', ',')} kHz';
}

/// A DAC-adatlap párbeszédablakban (a kártya „i” gombjáról).
Future<void> showDacInfo(BuildContext context, AudioDevice device) =>
    showGlassDialog<void>(context, _DacInfoDialog(device: device));

class _DacInfoDialog extends ConsumerWidget {
  const _DacInfoDialog({required this.device});
  final AudioDevice device;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final info = ref.watch(dacInfoProvider(device.id));
    return Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      DacInfoList(
        title: shortDeviceName(device.name),
        rows: info.value?.map((r) => (r.label, r.value)).toList(),
        error: info.hasError ? '${info.error}' : null,
      ),
      const SizedBox(height: VelaSpace.s4),
      Align(
        alignment: Alignment.centerRight,
        child: DialogButton(label: 'Bezárás', primary: true, onPressed: () => Navigator.of(context).pop()),
      ),
    ]);
  }
}

class _DacCard extends StatelessWidget {
  const _DacCard({required this.device, required this.profile, required this.checked, required this.onPressed});
  final AudioDevice device;
  final DeviceProfile profile;
  final bool checked;
  final VoidCallback onPressed;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final gold = c.qualityHires;
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s2, vertical: VelaSpace.s1),
      child: Semantics(
        button: true,
        selected: checked,
        label: 'Felismert DAC: ${device.name}',
        child: Material(
          color: Colors.transparent,
          child: InkWell(
            onTap: () {
              onPressed();
              MenuController.maybeOf(context)?.close();
            },
            borderRadius: BorderRadius.circular(12),
            child: Container(
              width: 320,
              padding: const EdgeInsets.all(VelaSpace.s3),
              decoration: BoxDecoration(
                borderRadius: BorderRadius.circular(12),
                gradient: LinearGradient(colors: [gold.withValues(alpha: 0.14), gold.withValues(alpha: 0.03)]),
                border: Border.all(color: checked ? gold : gold.withValues(alpha: 0.35)),
              ),
              child: Row(children: [
                Container(
                  width: 40,
                  height: 40,
                  decoration: BoxDecoration(
                    borderRadius: BorderRadius.circular(10),
                    color: gold.withValues(alpha: 0.16),
                    border: Border.all(color: gold.withValues(alpha: 0.4)),
                  ),
                  alignment: Alignment.center,
                  child: VelaSvgIcon(VelaIcons.dac, size: 20, color: gold),
                ),
                const SizedBox(width: VelaSpace.s3),
                Expanded(
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Text(shortDeviceName(device.name), style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
                    Text(checked ? 'USB DAC · ezt használod' : 'USB DAC', style: VelaTypography.meta.copyWith(color: c.textMuted)),
                    const SizedBox(height: VelaSpace.s1),
                    Wrap(spacing: 5, runSpacing: 4, children: [
                      const FormatTag('Bit-perfect', tone: TagTone.success),
                      if (profile.maxRate case final r?) FormatTag([formatRate(r), if (profile.maxBits case final b?) '$b bit'].join(' · '), tone: TagTone.hiRes),
                      if (profile.dop) const FormatTag('DSD', tone: TagTone.dsd),
                    ]),
                  ]),
                ),
                if (checked) VelaSvgIcon(VelaIcons.check, size: 16, color: gold),
                IconButton(
                  tooltip: 'DAC-adatlap',
                  visualDensity: VisualDensity.compact,
                  onPressed: () {
                    // Előbb a párbeszédablak (a menü bezárása után a kártya már nem él).
                    showDacInfo(context, device);
                    MenuController.maybeOf(context)?.close();
                  },
                  icon: Icon(Icons.info_outline, size: 18, color: gold),
                ),
              ]),
            ),
          ),
        ),
      ),
    );
  }
}

MenuStyle outputMenuStyle(BuildContext context) => MenuStyle(
      backgroundColor: WidgetStatePropertyAll(context.vela.backgroundPopover),
      surfaceTintColor: const WidgetStatePropertyAll(Colors.transparent),
      elevation: const WidgetStatePropertyAll(0),
      shadowColor: const WidgetStatePropertyAll(Colors.transparent),
      padding: const WidgetStatePropertyAll(EdgeInsets.symmetric(vertical: VelaSpace.s2)),
      shape: WidgetStatePropertyAll(RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(VelaRadius.card),
        side: BorderSide(color: context.vela.borderDefault),
      )),
    );

Widget outputMenuHeader(BuildContext context, String text) => Padding(
      padding: const EdgeInsets.fromLTRB(VelaSpace.s4, VelaSpace.s2, VelaSpace.s4, VelaSpace.s1),
      child: Text(text.toUpperCase(), style: VelaTypography.labelCaps.copyWith(color: context.vela.textMuted)),
    );

Widget outputMenuItem(BuildContext context,
    {required String label, String? hint, bool checked = false, bool dim = false, VoidCallback? onPressed, VelaIcons? icon}) {
  final c = context.vela;
  return Opacity(
    opacity: dim ? 0.6 : 1,
    child: MenuItemButton(
      onPressed: onPressed,
      leadingIcon: SizedBox(
        width: 18,
        child: checked
            ? VelaSvgIcon(VelaIcons.check, size: 16, color: c.actionAccent)
            : icon != null
                ? VelaSvgIcon(icon, size: 16, color: c.textSecondary)
                : null,
      ),
      trailingIcon: hint == null ? null : Text(hint, style: VelaTypography.meta.copyWith(color: c.textMuted)),
      child: ConstrainedBox(
        constraints: const BoxConstraints(minWidth: 220),
        child: Text(label, style: VelaTypography.body.copyWith(color: c.textPrimary)),
      ),
    ),
  );
}

/// A hangerő: a DAC hardveres hangereje (a jel bit-perfect marad). Ha a DAC nem kínál ilyet,
/// szürke és nem kattintható: a DAC gombjával állítható.
class VolumeControl extends ConsumerStatefulWidget {
  const VolumeControl({super.key, this.width = 88});
  final double width;

  @override
  ConsumerState<VolumeControl> createState() => _VolumeControlState();
}

class _VolumeControlState extends ConsumerState<VolumeControl> {
  double? _dragging;
  Future<void> _lastSet = Future.value();

  void _set(double v) {
    setState(() => _dragging = v);
    final id = ref.read(outputSettingsProvider).deviceId;
    _lastSet = ref.read(mediaLibraryProvider).setDeviceVolume(id, v).catchError((Object _) {});
  }

  /// A húzás vége: amint a DAC átvette az értéket, újra a DAC-ból olvasott hangerő látszik
  /// (így a DAC gombjával állított érték is).
  Future<void> _end() async {
    await _lastSet;
    if (!mounted) return;
    ref.invalidate(deviceVolumeProvider);
    setState(() => _dragging = null);
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final volume = ref.watch(deviceVolumeProvider).value;
    final enabled = volume != null;
    final value = _dragging ?? volume ?? 1.0;
    final slider = SliderTheme(
      data: SliderTheme.of(context).copyWith(
        trackHeight: 4,
        thumbShape: RoundSliderThumbShape(enabledThumbRadius: enabled ? 6 : 0),
        overlayShape: const RoundSliderOverlayShape(overlayRadius: 10),
        activeTrackColor: c.textPrimary,
        inactiveTrackColor: c.textPrimary.withValues(alpha: 0.14),
        disabledActiveTrackColor: c.textMuted,
        disabledInactiveTrackColor: c.textPrimary.withValues(alpha: 0.08),
        thumbColor: c.textPrimary,
      ),
      child: Slider(
        value: value.clamp(0, 1),
        onChanged: enabled ? _set : null,
        onChangeEnd: enabled ? (_) => _end() : null,
      ),
    );
    return Tooltip(
      message: enabled ? 'A DAC hangereje: ${(value * 100).round()}% (bit-perfect marad)' : 'A hangerőt a DAC gombjával állítsd',
      child: Semantics(
        label: 'Hangerő',
        enabled: enabled,
        child: Opacity(
          opacity: enabled ? 1 : 0.45,
          child: Row(mainAxisSize: MainAxisSize.min, children: [
            VelaSvgIcon(enabled ? VelaIcons.speaker : VelaIcons.key, size: 16, color: c.textSecondary),
            SizedBox(width: widget.width, child: slider),
          ]),
        ),
      ),
    );
  }
}
