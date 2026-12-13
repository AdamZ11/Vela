import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

import '../lyrics/lyrics_page.dart';
import '../open_files.dart';
import '../shell/connect_pill.dart';
import '../shell/queue_panel.dart';
import 'empty_state.dart';
import 'file_details.dart';

/// A Windows a kimeneteket „végpont (eszköz)” alakban nevezi meg. Ha a végpont általános
/// („Hangszórók”), az eszköz neve a beszédes: „Hangszórók (FiiO BTR17)” → „FiiO BTR17”;
/// különben a végponté: „Digital Audio (S/PDIF) (High Definition Audio Device)” →
/// „Digital Audio (S/PDIF)”.
String shortDeviceName(String name) {
  final s = name.trim();
  if (!s.endsWith(')')) return s;
  var depth = 0;
  for (var i = s.length - 1; i >= 0; i--) {
    if (s[i] == ')') depth++;
    if (s[i] == '(' && --depth == 0) {
      final endpoint = s.substring(0, i).trim();
      final device = s.substring(i + 1, s.length - 1).trim();
      if (endpoint.isEmpty) return device;
      return _genericEndpoints.contains(endpoint.toLowerCase()) ? device : endpoint;
    }
  }
  return s;
}

const _genericEndpoints = {
  'hangszórók',
  'hangszóró',
  'speakers',
  'speaker',
  'fejhallgató',
  'fejhallgatók',
  'headphones',
  'headset',
  'headset earphone',
  'line out',
  'vonali kimenet',
  'kimenet',
  'output',
  'digitális kimenet',
};

/// A képernyő teteje: honnan szól (album / mappa), megnyitás, kimeneti eszköz.
class TopBar extends ConsumerWidget {
  const TopBar({super.key, this.onClose});

  /// A zenetárból megnyitva: vissza a zenetárba.
  final VoidCallback? onClose;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final item = ref.watch(playerProvider.select((s) => s.current));
    // Távvezérléskor a helyi kimenet és a fájlmegnyitás nem tartozik ide: a szóló eszköz látszik.
    final remote = ref.watch(playerProvider.select((s) => s.isRemote));
    return Row(
      children: [
        if (onClose != null) ...[
          VelaIconButton(icon: VelaIcons.chevronDown, label: 'Vissza (Esc)', size: 40, onPressed: onClose),
          const SizedBox(width: VelaSpace.s2),
        ],
        Expanded(child: item == null ? const SizedBox() : _PlayingFrom(item: item)),
        const SizedBox(width: VelaSpace.s3),
        if (item != null) ...[
          if (item.track != null) ...[
            VelaIconButton(icon: VelaIcons.lyrics, label: 'Dalszöveg', size: 40, iconSize: 18, onPressed: () => toggleLyrics(ref)),
            const SizedBox(width: VelaSpace.s2),
          ],
          PillButton(icon: VelaIcons.queue, label: 'Sor', onPressed: ref.read(queuePanelOpenProvider.notifier).toggle),
          const SizedBox(width: VelaSpace.s2),
          if (!remote) ...[
            VelaIconButton(icon: VelaIcons.info, label: 'Fájl és jelút (I)', size: 40, iconSize: 18, onPressed: () => showFileDetails(context)),
            const SizedBox(width: VelaSpace.s2),
          ],
        ],
        if (remote)
          const ConnectPill()
        else ...[
          const _OpenMenu(),
          const SizedBox(width: VelaSpace.s2),
          const _OutputMenu(),
        ],
      ],
    );
  }
}

class _PlayingFrom extends ConsumerWidget {
  const _PlayingFrom({required this.item});
  final QueueItem item;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final from = ref.watch(playerProvider.select((s) => s.from));
    final album = ref.watch(trackViewProvider(item)).album;
    final (name, kind) = from != null
        ? (from.name, from.kind)
        : album != null
            ? (album, 'album')
            : (folderName(item.location), 'mappa');
    final base = VelaTypography.bodySm.copyWith(color: const Color(0xFFD4D4D8));
    return Text.rich(
      TextSpan(children: [
        const TextSpan(text: 'Lejátszás innen: '),
        TextSpan(text: name, style: TextStyle(color: context.vela.textPrimary, fontWeight: FontWeight.w600)),
        TextSpan(text: ' · $kind'),
      ]),
      style: base,
      maxLines: 1,
      overflow: TextOverflow.ellipsis,
    );
  }
}

MenuStyle _menuStyle(BuildContext context) => MenuStyle(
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

Widget _menuHeader(BuildContext context, String text) => Padding(
      padding: const EdgeInsets.fromLTRB(VelaSpace.s4, VelaSpace.s2, VelaSpace.s4, VelaSpace.s1),
      child: Text(text.toUpperCase(), style: VelaTypography.labelCaps.copyWith(color: context.vela.textMuted)),
    );

Widget _menuItem(BuildContext context, {required String label, String? hint, bool checked = false, VoidCallback? onPressed, VelaIcons? icon}) {
  final c = context.vela;
  return MenuItemButton(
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
  );
}

class _OpenMenu extends ConsumerWidget {
  const _OpenMenu();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final hasQueue = ref.watch(playerProvider.select((s) => s.hasQueue));
    return MenuAnchor(
      style: _menuStyle(context),
      alignmentOffset: const Offset(0, VelaSpace.s2),
      menuChildren: [
        _menuItem(context, label: 'Mappa megnyitása…', icon: VelaIcons.folder, onPressed: () => pickFolder(ref)),
        _menuItem(context, label: 'Fájlok megnyitása…', icon: VelaIcons.file, onPressed: () => pickFiles(ref)),
        if (hasQueue) ...[
          const Divider(),
          _menuHeader(context, 'A sor végére'),
          _menuItem(context, label: 'Mappa…', icon: VelaIcons.plus, onPressed: () => pickFolder(ref, append: true)),
          _menuItem(context, label: 'Fájlok…', icon: VelaIcons.plus, onPressed: () => pickFiles(ref, append: true)),
        ],
      ],
      builder: (context, controller, _) => PillButton(
        icon: VelaIcons.plus,
        label: 'Megnyitás',
        onPressed: () => controller.isOpen ? controller.close() : controller.open(),
      ),
    );
  }
}

class _OutputMenu extends ConsumerWidget {
  const _OutputMenu();

  static const _holds = <(String, HoldPolicy)>[
    ('Azonnal elengedi', HoldPolicy.releaseImmediately()),
    ('30 másodpercig', HoldPolicy.forDuration(Duration(seconds: 30))),
    ('5 percig', HoldPolicy.forDuration(Duration(minutes: 5))),
    ('Amíg a Vela fut', HoldPolicy.forever()),
  ];

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final settings = ref.watch(outputSettingsProvider);
    final (device, open) = ref.watch(playerProvider.select((s) => (s.device, s.deviceOpen)));
    final devices = ref.watch(devicesProvider);
    final notifier = ref.read(outputSettingsProvider.notifier);

    final chosen = devices.value?.where((d) => d.id == settings.deviceId).firstOrNull;
    final name = open && device != null
        ? shortDeviceName(device)
        : chosen != null
            ? shortDeviceName(chosen.name)
            : 'Alapértelmezett kimenet';
    final label = open ? '$name · ${settings.asio ? 'ASIO' : 'kizárólagos mód'}' : name;

    return MenuAnchor(
      style: _menuStyle(context),
      alignmentOffset: const Offset(0, VelaSpace.s2),
      onOpen: () => ref.invalidate(devicesProvider),
      menuChildren: [
        _menuHeader(context, 'Kimeneti eszköz'),
        _menuItem(context,
            label: 'A Windows alapértelmezettje', checked: settings.deviceId == null, onPressed: () => notifier.setDevice(null)),
        ...switch (devices) {
          AsyncData(:final value) => [
              for (final d in value.where((d) => !d.asio))
                _menuItem(context,
                    label: shortDeviceName(d.name),
                    hint: d.isDefault ? 'alapértelmezett' : null,
                    checked: d.id == settings.deviceId,
                    onPressed: () => notifier.setDevice(d.id)),
              if (value.any((d) => d.asio)) ...[
                const Divider(),
                _menuHeader(context, 'ASIO'),
                for (final d in value.where((d) => d.asio))
                  _menuItem(context,
                      label: d.name, checked: d.id == settings.deviceId, onPressed: () => notifier.setDevice(d.id)),
              ],
            ],
          AsyncError(:final error) => [_menuItem(context, label: 'Az eszközök nem olvashatók: $error')],
          _ => [_menuItem(context, label: 'Eszközök keresése…')],
        },
        const Divider(),
        _menuHeader(context, 'DAC megtartása szünetben'),
        for (final (text, hold) in _holds)
          _menuItem(context, label: text, checked: settings.hold == hold, onPressed: () => notifier.setHold(hold)),
      ],
      builder: (context, controller, _) => Tooltip(
        message: 'Kimeneti eszköz és szünet',
        child: PillButton(
          icon: VelaIcons.dac,
          label: label,
          onPressed: () => controller.isOpen ? controller.close() : controller.open(),
        ),
      ),
    );
  }
}
