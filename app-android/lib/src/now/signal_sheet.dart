/// A jelút alsó lapon: forrás → (átkódolás) → lejátszó → átvitel → kimenet, és hogy
/// bit-perfect-e; alatta a kimenet választása. Androidon a kimenet vagy bit-perfect USB,
/// vagy a rendszer keverője (hangszóró, vezetékes, Bluetooth, USB bit-perfect mód nélkül).
library;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

import '../platform.dart';

import '../settings/settings_page.dart' show mixerDeviceId;
import '../widgets.dart';

Future<void> showSignalSheet(BuildContext context) => showVelaSheet<void>(
      context,
      builder: (context) => const SingleChildScrollView(
        padding: EdgeInsets.fromLTRB(pageMargin - 6, 0, pageMargin - 6, 16),
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          SignalPath(),
          SizedBox(height: 18),
          OutputPicker(),
        ]),
      ),
    );

/// Csak a kimenet választása (a beállításokból).
Future<void> showOutputSheet(BuildContext context) => showVelaSheet<void>(
      context,
      builder: (context) => const SingleChildScrollView(
        padding: EdgeInsets.fromLTRB(pageMargin - 6, 8, pageMargin - 6, 16),
        child: OutputPicker(),
      ),
    );

/// A kimenet fajtája az azonosítóból (`android:usb` → `usb`).
String? outputKind(String? deviceId) =>
    deviceId != null && deviceId.startsWith('android:') && deviceId != mixerDeviceId ? deviceId.substring('android:'.length) : null;

VelaIcons outputIcon(String? kind) => switch (kind) {
      'usb' => VelaIcons.usb,
      'bluetooth' => VelaIcons.bluetooth,
      'wired' => VelaIcons.headphones,
      'speaker' => VelaIcons.phone,
      _ => VelaIcons.speaker,
    };

/// A választott kimenet neve a beállításokhoz.
String outputChoiceLabel(String? deviceId) => switch (outputKind(deviceId)) {
      'usb' => 'USB DAC',
      'bluetooth' => 'Bluetooth',
      'wired' => 'Vezetékes',
      'speaker' => 'Hangszóró',
      _ => 'Automatikus',
    };

/// A kimenet választása: automatikus (USB DAC-ra bit-perfect, ha lehet, különben ahová a
/// rendszer küldi), vagy egy csatlakoztatott kimenet.
class OutputPicker extends ConsumerWidget {
  const OutputPicker({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final chosen = ref.watch(outputSettingsProvider.select((o) => o.deviceId));
    final devices = ref.watch(devicesProvider).value ?? const <AudioDevice>[];
    final settings = ref.read(outputSettingsProvider.notifier);
    final missing = outputKind(chosen) != null && !devices.any((d) => d.id == chosen);
    final usb = devices.where((d) => outputKind(d.id) == 'usb').firstOrNull;
    return Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Padding(
        padding: const EdgeInsets.fromLTRB(6, 0, 6, 10),
        child: Text('Kimenet', style: VelaTypography.h2.copyWith(fontSize: 18, color: c.textPrimary)),
      ),
      Padding(
        padding: const EdgeInsets.only(bottom: 6),
        child: ConnectDeviceTile(
          icon: VelaIcons.sparkle,
          name: 'Automatikus',
          subtitle: chosen == mixerDeviceId
              ? 'Ahová a rendszer küldi, mindig a keverőn át (a bit-perfect ki van kapcsolva).'
              : (usb != null ? 'Most: ${usb.name}, bit-perfect, ha lehet.' : 'USB DAC-ra bit-perfect, ha lehet; különben ahová a rendszer küldi.'),
          selected: outputKind(chosen) == null,
          onTap: outputKind(chosen) == null ? null : () => settings.setDevice(null),
        ),
      ),
      for (final d in devices)
        Padding(
          padding: const EdgeInsets.only(bottom: 6),
          child: ConnectDeviceTile(
            icon: outputIcon(outputKind(d.id)),
            name: d.name,
            subtitle: d.note ?? '',
            selected: d.id == chosen,
            onTap: d.id == chosen ? null : () => settings.setDevice(d.id),
          ),
        ),
      const DacVolume(),
      if (usb != null)
        Align(
          alignment: Alignment.centerLeft,
          child: TextButton.icon(
            onPressed: () => showVelaSheet<void>(context, scrollable: true, builder: (_) => const DacInfoSheet()),
            icon: Icon(Icons.info_outline, size: 18, color: c.qualityHires),
            label: Text('DAC-adatlap', style: VelaTypography.body.copyWith(color: c.qualityHires)),
          ),
        ),
      if (missing)
        Padding(
          padding: const EdgeInsets.fromLTRB(6, 4, 6, 0),
          child: Text(
            'A választott kimenet (${outputChoiceLabel(chosen)}) nincs csatlakoztatva: most a rendszer választ.',
            style: VelaTypography.bodySm.copyWith(color: c.statusWarning, height: 1.45),
          ),
        ),
      Padding(
        padding: const EdgeInsets.fromLTRB(6, 6, 0, 0),
        child: Row(children: [
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text('Saját USB-meghajtó', style: VelaTypography.body.copyWith(color: c.textPrimary)),
              Text('Az USB DAC-ot a Vela közvetlenül hajtja meg: bit-perfect minden telefonon.',
                  style: VelaTypography.bodySm.copyWith(color: c.textMuted, height: 1.4)),
            ]),
          ),
          Switch(value: ref.watch(usbDirectProvider), onChanged: ref.read(usbDirectProvider.notifier).set),
        ]),
      ),
      Padding(
        padding: const EdgeInsets.fromLTRB(6, 8, 6, 0),
        child: Text(
          'Bit-perfect USB DAC-on lehet: a saját meghajtóval mindig, nélküle Android 14-től, ha a telefon engedi. Bluetooth-on a rendszer mindig újrakódolja a jelet.',
          style: VelaTypography.bodySm.copyWith(color: c.textMuted, height: 1.45),
        ),
      ),
    ]);
  }
}

/// A DAC hardveres hangereje, amíg a saját USB-meghajtón szól (a lejátszás változásakor újra
/// lekérdezi: a DAC-ot csak lejátszás közben és utána a tartási időben fogja a Vela).
final _dacVolumeProvider = StreamProvider.autoDispose<double?>((ref) {
  ref.watch(playerProvider.select((s) => (s.current, s.verdict?.bitPerfect, s.outputError)));
  final id = ref.watch(outputSettingsProvider.select((o) => o.deviceId));
  return pollDeviceVolume(ref, ref.watch(mediaLibraryProvider), id);
});

/// A DAC adatlapja alsó lapon (a saját USB-meghajtó szerint).
class DacInfoSheet extends ConsumerWidget {
  const DacInfoSheet({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final info = ref.watch(dacInfoProvider('android:usb'));
    final devices = ref.watch(devicesProvider).value ?? const <AudioDevice>[];
    final name = devices.where((d) => outputKind(d.id) == 'usb').firstOrNull?.name ?? 'USB DAC';
    return SingleChildScrollView(
      padding: const EdgeInsets.fromLTRB(22, 0, 22, 22),
      child: DacInfoList(
        title: name,
        rows: info.value?.map((r) => (r.label, r.value)).toList(),
        error: info.hasError ? '${info.error}' : null,
      ),
    );
  }
}

/// Hangerő-csúszka a DAC-hoz: a DAC saját hangerejét állítja, a jel bit-perfect marad. Csak
/// akkor látszik, ha a DAC felkínálja, és épp a Velánál van.
class DacVolume extends ConsumerStatefulWidget {
  const DacVolume({super.key});

  @override
  ConsumerState<DacVolume> createState() => _DacVolumeState();
}

class _DacVolumeState extends ConsumerState<DacVolume> {
  double? _dragging;

  void _set(double v) {
    setState(() => _dragging = v);
    final id = ref.read(outputSettingsProvider).deviceId;
    ref.read(mediaLibraryProvider).setDeviceVolume(id, v).catchError((Object _) {});
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final volume = ref.watch(_dacVolumeProvider).value;
    if (volume == null) return const SizedBox.shrink();
    final value = (_dragging ?? volume).clamp(0.0, 1.0);
    return Padding(
      padding: const EdgeInsets.fromLTRB(6, 6, 6, 2),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Row(children: [
          Text('A DAC hangereje', style: VelaTypography.body.copyWith(color: c.textPrimary)),
          const Spacer(),
          Text('${(value * 100).round()}%', style: VelaTypography.mono.copyWith(fontSize: 12, color: c.textSecondary)),
        ]),
        Semantics(
          label: 'A DAC hangereje',
          child: Slider(
            value: value,
            onChanged: _set,
            onChangeEnd: (_) {
              setState(() => _dragging = null);
              ref.invalidate(_dacVolumeProvider);
            },
          ),
        ),
        Text('A DAC-ban állítja: a jel bit-perfect marad.',
            style: VelaTypography.bodySm.copyWith(color: c.textMuted, height: 1.4)),
      ]),
    );
  }
}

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
