import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:qr_flutter/qr_flutter.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

import '../login/login_page.dart' show digitsOnly;
import '../now_playing/top_bar.dart' show shortDeviceName;
import '../update/update_ui.dart';
import '../version.dart';

enum _Section { playback, automix, account, update, about }

/// Beállítások: Lejátszás, Automix és keverés, Fiók és szerver, Frissítés, Névjegy.
class SettingsPage extends ConsumerStatefulWidget {
  const SettingsPage({super.key, this.section});

  /// A megnyitandó rész neve (pl. `automix`).
  final String? section;

  @override
  ConsumerState<SettingsPage> createState() => _SettingsPageState();
}

class _SettingsPageState extends ConsumerState<SettingsPage> {
  late _Section _section = _named(widget.section) ?? _Section.playback;

  static _Section? _named(String? name) => _Section.values.where((s) => s.name == name).firstOrNull;

  @override
  void didUpdateWidget(SettingsPage old) {
    super.didUpdateWidget(old);
    final s = _named(widget.section);
    if (widget.section != old.section && s != null) _section = s;
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final nav = SizedBox(
      width: 220,
      child: GlassPanel(
        padding: const EdgeInsets.all(VelaSpace.s2),
        child: Column(mainAxisSize: MainAxisSize.min, children: [
          for (final (s, icon, label) in const [
            (_Section.playback, VelaIcons.monitor, 'Lejátszás'),
            (_Section.automix, VelaIcons.shuffle, 'Automix és keverés'),
            (_Section.account, VelaIcons.artist, 'Fiók és szerver'),
            (_Section.update, VelaIcons.refresh, 'Frissítés'),
            (_Section.about, VelaIcons.info, 'Névjegy'),
          ])
            _NavItem(icon: icon, label: label, selected: _section == s, onTap: () => setState(() => _section = s)),
        ]),
      ),
    );
    final body = switch (_section) {
      _Section.playback => const _Playback(),
      _Section.automix => const _Automix(),
      _Section.account => const _Account(),
      _Section.update => UpdateSettings(
          group: _Group.new,
          row: ({required title, text, trailing}) => _Row(title: title, text: text, trailing: trailing),
          button: ({required label, onPressed}) => _Button(label: label, onPressed: onPressed),
        ),
      _Section.about => const _About(),
    };
    return ListView(
      padding: const EdgeInsets.only(bottom: VelaSpace.s8),
      children: [
        Text('Beállítások', style: VelaTypography.display.copyWith(fontSize: 40, color: c.textPrimary)),
        const SizedBox(height: VelaSpace.s6),
        Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          nav,
          const SizedBox(width: VelaSpace.s5),
          // Az Align kell: az Expanded szoros korlátja mellett a maxWidth nem hatna (kinagyítva szétfolyna).
          Expanded(child: Align(alignment: Alignment.topLeft, child: ConstrainedBox(constraints: const BoxConstraints(maxWidth: 760), child: body))),
        ]),
      ],
    );
  }
}

class _NavItem extends StatelessWidget {
  const _NavItem({required this.icon, required this.label, required this.selected, required this.onTap});
  final VelaIcons icon;
  final String label;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Semantics(
      button: true,
      selected: selected,
      child: InkWell(
        borderRadius: BorderRadius.circular(VelaRadius.control),
        onTap: onTap,
        child: Container(
          height: 38,
          padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s3),
          decoration: BoxDecoration(color: selected ? const Color(0x1FFFFFFF) : Colors.transparent, borderRadius: BorderRadius.circular(VelaRadius.control)),
          child: Row(children: [
            VelaSvgIcon(icon, size: 16, color: selected ? c.textPrimary : c.textSecondary),
            const SizedBox(width: VelaSpace.s3),
            Flexible(
              child: Text(
                label,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: VelaTypography.body.copyWith(color: selected ? c.textPrimary : c.textSecondary, fontWeight: selected ? FontWeight.w600 : FontWeight.w400),
              ),
            ),
          ]),
        ),
      ),
    );
  }
}

/// Egy beállításcsoport („KIMENET”) üvegkártyán.
class _Group extends StatelessWidget {
  const _Group(this.title, this.children);
  final String title;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.only(bottom: VelaSpace.s4),
        child: GlassPanel(
          padding: const EdgeInsets.fromLTRB(VelaSpace.s5, VelaSpace.s4, VelaSpace.s5, VelaSpace.s2),
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            Text(title.toUpperCase(), style: VelaTypography.labelCaps.copyWith(color: context.vela.textMuted)),
            const SizedBox(height: VelaSpace.s2),
            for (final (i, w) in children.indexed) ...[if (i > 0) Divider(height: 1, color: context.vela.borderSubtle), w],
          ]),
        ),
      );
}

/// Egy beállítás: név és leírás balra, a vezérlő jobbra.
class _Row extends StatelessWidget {
  const _Row({required this.title, this.text, this.trailing, this.leading});
  final String title;
  final String? text;
  final Widget? trailing;
  final Widget? leading;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: VelaSpace.s3),
      child: Row(children: [
        if (leading != null) ...[leading!, const SizedBox(width: VelaSpace.s3)],
        Expanded(
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(title, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
            if (text != null) Text(text!, style: VelaTypography.meta.copyWith(color: c.textSecondary)),
          ]),
        ),
        if (trailing != null) ...[const SizedBox(width: VelaSpace.s4), trailing!],
      ]),
    );
  }
}

class _Playback extends ConsumerWidget {
  const _Playback();

  static const _holds = <(int, String)>[(0, 'Azonnal'), (30000, '30 mp'), (300000, '5 perc'), (-1, 'Amíg fut')];

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final out = ref.watch(outputSettingsProvider);
    final outCtl = ref.read(outputSettingsProvider.notifier);
    final devices = ref.watch(devicesProvider);
    final quality = ref.watch(streamQualityProvider);
    final transcoding = ref.watch(serverInfoProvider).value?.transcoding ?? const <String>[];
    final s = ref.watch(playerProvider);
    final holdMs = out.hold.millis;

    final all = devices.value ?? const <AudioDevice>[];
    final asioDrivers = all.where((d) => d.asio).toList();
    // ASIO csak akkor választható, ha a build tartalmazza, és van telepített meghajtó.
    final asioOffered = out.asio || (ref.read(mediaLibraryProvider).asioAvailable && asioDrivers.isNotEmpty);
    final items = <DropdownMenuItem<String?>>[
      if (!out.asio) const DropdownMenuItem(value: null, child: Text('A Windows alapértelmezettje')),
      for (final d in all.where((d) => d.asio == out.asio))
        DropdownMenuItem(
          value: d.id,
          child: Text(d.asio ? d.name : shortDeviceName(d.name) + (d.isDefault ? ' · alapértelmezett' : '')),
        ),
    ];
    // A kiválasztott eszköz most nincs a listán (kihúzták, vagy még töltődik a lista).
    if (out.deviceId != null && !items.any((i) => i.value == out.deviceId)) {
      final name = out.asio ? out.deviceId!.substring('asio:'.length) : 'A korábbi eszköz';
      items.add(DropdownMenuItem(value: out.deviceId, child: Text('$name · nem elérhető')));
    }
    final deviceMenu = DropdownButton<String?>(
      value: out.deviceId,
      underline: const SizedBox(),
      dropdownColor: c.backgroundPopover,
      borderRadius: BorderRadius.circular(VelaRadius.card),
      style: VelaTypography.bodySm.copyWith(color: c.textPrimary),
      onTap: () => ref.invalidate(devicesProvider),
      items: items,
      onChanged: outCtl.setDevice,
    );

    final verdict = s.verdict;
    final source = s.source;
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      _Group('Kimenet', [
        _Row(
          title: 'Mód',
          text: out.asio
              ? 'ASIO-n a DAC meghajtója közvetlenül kapja a hangot; a DSD natívan is mehet.'
              : 'Kizárólagos módban csak a Vela szól, a Windows keverője kimarad.',
          trailing: Segmented<bool>(
            options: [(false, 'WASAPI kizárólagos'), if (asioOffered) (true, 'ASIO')],
            selected: out.asio,
            onSelected: (asio) {
              if (asio == out.asio) return;
              // ASIO-ra váltáskor az első meghajtó, vissza a Windows alapértelmezettje.
              outCtl.setDevice(asio ? asioDrivers.firstOrNull?.id : null);
            },
          ),
        ),
        _Row(
          title: out.asio ? 'ASIO-meghajtó' : 'Eszköz',
          text: out.asio
              ? 'A DAC gyártójának ASIO-meghajtója; kihúzáskor a lejátszás megáll.'
              : 'A rendszer hangkártyái és az USB DAC-ok; kihúzáskor a lejátszás megáll.',
          trailing: deviceMenu,
        ),
        if (out.asio)
          _Row(
            title: 'DSD',
            text: out.nativeDsd
                ? 'Natívan, ha a meghajtó tudja ezt a rátát; különben DoP-pal.'
                : 'DoP: PCM keretekben, ha a DAC natívan nem fogadja jól.',
            trailing: Segmented<bool>(
              options: const [(true, 'Natív'), (false, 'DoP')],
              selected: out.nativeDsd,
              onSelected: outCtl.setNativeDsd,
            ),
          ),
        _Row(
          title: 'DAC megtartása szünetben',
          text: 'Ennyi ideig marad a Veláé a DAC szünetben, utána más programok is használhatják.',
          trailing: Segmented<int>(
            options: _holds,
            selected: _holds.any((h) => h.$1 == holdMs) ? holdMs : 30000,
            onSelected: (ms) => outCtl.setHold(HoldPolicy.fromMillis(ms)),
          ),
        ),
      ]),
      _Group('Lejátszás', [
        const _Row(title: 'Hangerő', text: 'A DAC-on állítva a jel érintetlen marad (bit-perfect).', trailing: Segmented<int>(options: [(0, 'A DAC-on')], selected: 0)),
        const _Row(title: 'Hézagmentes lejátszás', text: 'A következő szám előre betöltődik; albumokon nincs csend a számok között.', trailing: _Always()),
        _Row(
          title: 'Minőség távoli eléréskor',
          text: transcoding.isEmpty
              ? 'A szerveren ki van kapcsolva az átkódolás, ezért mindig az eredeti fájl szól.'
              : 'VPN-en át, ha lassú a kapcsolat. Otthon mindig az eredeti fájl szól.',
          trailing: Segmented<StreamQuality>(
            options: [for (final q in StreamQuality.values) if (q != StreamQuality.opus128 && (q.format == null || transcoding.contains(q.format))) (q, q.label)],
            selected: quality,
            onSelected: ref.read(streamQualityProvider.notifier).set,
          ),
        ),
        _Row(
          title: 'Automatikus folytatás',
          text: 'Ha a sor végére érsz, hasonló dalok jönnek a szerverről (tempó, hangnem és hangulat szerint). A rádió mindig folytatódik.',
          trailing: Segmented<bool>(
            options: const [(true, 'Be'), (false, 'Ki')],
            selected: ref.watch(autoContinueProvider),
            onSelected: ref.read(autoContinueProvider.notifier).set,
          ),
        ),
      ]),
      if (verdict != null && source != null)
        Container(
          padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s4, vertical: VelaSpace.s3),
          decoration: BoxDecoration(
            color: (verdict.bitPerfect ? c.statusSuccess : c.statusWarning).withValues(alpha: 0.1),
            borderRadius: BorderRadius.circular(VelaRadius.card),
            border: Border.all(color: (verdict.bitPerfect ? c.statusSuccess : c.statusWarning).withValues(alpha: 0.4)),
          ),
          child: Row(children: [
            VelaSvgIcon(verdict.bitPerfect ? VelaIcons.check : VelaIcons.warning, size: 16, color: verdict.bitPerfect ? c.statusSuccessText : c.statusWarning),
            const SizedBox(width: VelaSpace.s3),
            Expanded(
              child: Text.rich(
                TextSpan(children: [
                  TextSpan(text: verdict.bitPerfect ? 'Bit-perfect. ' : '${verdict.chipText}. ', style: const TextStyle(fontWeight: FontWeight.w700)),
                  TextSpan(
                    text: verdict.bitPerfect
                        ? 'A legutóbbi szám pontosan úgy ment ki, ahogy a fájlban van: ${sourceLine(source)}.'
                        : verdict.reasons.join(' · '),
                  ),
                ]),
                style: VelaTypography.bodySm.copyWith(color: verdict.bitPerfect ? c.statusSuccessText : c.statusWarning),
              ),
            ),
          ]),
        ),
    ]);
  }
}

/// Automix: ki/be és az átmenet hossza ezen a gépen; a tempó- és hangnem-illesztést a
/// szerver adminja állítja.
class _Automix extends ConsumerWidget {
  const _Automix();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final settings = ref.watch(automixSettingsProvider);
    final notifier = ref.read(automixSettingsProvider.notifier);
    final view = ref.watch(playerProvider.select((s) => s.automix));
    final known = settings.on && view.steps.isNotEmpty;
    Widget chip(String label, bool on) => FormatTag(on ? label : '$label: ki', tone: on ? TagTone.success : TagTone.neutral);
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      _Group('Automix', [
        _Row(
          leading: AutomixGlyph(size: 28, muted: !settings.on),
          title: 'Automix',
          text: 'DJ-szerű átmenetek a szerver számai között: ütemre igazítva, tempó és hangnem szerint.',
          trailing: VelaToggle(on: settings.on, label: settings.on ? 'Automix kikapcsolása' : 'Automix bekapcsolása', onChanged: notifier.setOn),
        ),
        _Row(
          title: 'Átmenet',
          text: 'Ilyen hosszan szól együtt a két szám (2–16 mp). Rövid számoknál rövidebb lehet.',
          trailing: SizedBox(
            width: 260,
            child: Row(children: [
              Expanded(child: AutomixLengthSlider(seconds: settings.length, onChanged: notifier.setLength)),
              SizedBox(width: 44, child: Text('${settings.length} mp', textAlign: TextAlign.right, style: VelaTypography.mono.copyWith(fontSize: 13, color: c.textPrimary))),
            ]),
          ),
        ),
        _Row(
          title: 'Illesztés',
          text: known
              ? 'A szerver beállítása (a webes felületen az admin állítja).'
              : 'A tempó- és hangnem-illesztést, és hogy albumon belül kikapcsol-e, a szerver adminja állítja.',
          trailing: known
              ? Wrap(spacing: 6, runSpacing: 6, children: [
                  chip('Tempó', view.tempoMatch),
                  chip('Hangnem', view.keyMatch),
                  chip('Albumon belül ki', view.skipAlbums),
                ])
              : null,
        ),
        const _Row(
          title: 'Keverési görbe',
          text: 'Egyenletes teljesítményű: a két szám együtt sem szól hangosabban, mint külön.',
          trailing: Segmented<int>(options: [(0, 'Egyenletes')], selected: 0),
        ),
      ]),
      Container(
        padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s4, vertical: VelaSpace.s3),
        decoration: BoxDecoration(
          color: c.brandAmber.withValues(alpha: 0.08),
          borderRadius: BorderRadius.circular(VelaRadius.card),
          border: Border.all(color: c.brandAmber.withValues(alpha: 0.3)),
        ),
        child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Padding(padding: const EdgeInsets.only(top: 2), child: VelaSvgIcon(VelaIcons.info, size: 16, color: c.brandAmber)),
          const SizedBox(width: VelaSpace.s3),
          Expanded(
            child: Text.rich(
              const TextSpan(children: [
                TextSpan(text: 'Csak az átmenet keveredik. ', style: TextStyle(fontWeight: FontWeight.w700)),
                TextSpan(
                  text: 'Az átúsztatás idején a jelút „Automix · PCM”, előtte és utána újra bit-perfect. '
                      'DSD-nél és eltérő mintavételnél nincs átmenet: ott a váltás hézagmentes és bit-perfect marad, '
                      'ahogy egy album egymást követő számainál is.',
                ),
              ]),
              style: VelaTypography.bodySm.copyWith(color: c.textSecondary),
            ),
          ),
        ]),
      ),
    ]);
  }
}

class _Always extends StatelessWidget {
  const _Always();

  @override
  Widget build(BuildContext context) => Text('mindig be', style: VelaTypography.bodySm.copyWith(color: context.vela.statusSuccessText));
}

class _Account extends ConsumerWidget {
  const _Account();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final session = ref.watch(sessionProvider).value;
    if (session is! LoggedIn) return const SizedBox();
    final online = ref.watch(connectionProvider).online;
    final info = ref.watch(serverInfoProvider).value;
    final sessions = ref.watch(mySessionsProvider);
    final api = session.client;
    final count = sessions.value?.length;

    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      _Group('Szerver', [
        _Row(
          leading: VelaSvgIcon(VelaIcons.server, size: 18, color: c.textSecondary),
          title: session.serverName,
          text: [
            '${api.baseUrl.host}:${api.baseUrl.port}',
            if (info != null) 'Vela ${info.version}',
            if (info != null) '${info.library.albums} album',
            online ? 'online' : 'nincs kapcsolat',
          ].join(' · '),
          trailing: _Button(label: 'Másik szerver', onPressed: () => ref.read(sessionProvider.notifier).logout(otherServer: true)),
        ),
      ]),
      _Group('Fiók', [
        _Row(
          title: session.user.shownName,
          text: [session.user.role == Role.admin ? 'Adminisztrátor' : 'Hallgató', if (count != null) '$count eszközön bejelentkezve'].join(' · '),
          trailing: _Button(label: 'Jelszócsere', icon: VelaIcons.key, onPressed: () => showPasswordDialog(context)),
        ),
        ...switch (sessions) {
          AsyncValue(:final value?) => [
              for (final s in value)
                _Row(
                  leading: VelaSvgIcon((s.client ?? '').toLowerCase().contains('android') ? VelaIcons.phone : VelaIcons.monitor, size: 18, color: c.textSecondary),
                  title: s.current ? 'Ez a gép · ${s.deviceName}' : s.deviceName,
                  text: s.current ? 'Most aktív' : (s.lastSeenAt == null ? null : 'Utoljára: ${_ago(s.lastSeenAt!)}'),
                  trailing: s.current
                      ? Text('ez az eszköz', style: VelaTypography.meta.copyWith(color: c.textMuted))
                      : _Button(
                          label: 'Kijelentkeztetés',
                          danger: true,
                          onPressed: () async {
                            try {
                              await api.revokeSession(s.id);
                              ref.invalidate(mySessionsProvider);
                              ref.read(toastProvider.notifier).show('Kijelentkeztetve', detail: s.deviceName);
                            } on ApiException catch (e) {
                              ref.read(toastProvider.notifier).show('Nem sikerült', detail: e.message, tone: ToastTone.error);
                            }
                          },
                        ),
                ),
            ],
          AsyncError(:final error) => [_Row(title: 'Az eszközök nem tölthetők be', text: '$error')],
          _ => [const _Row(title: 'Eszközök betöltése…')],
        },
      ]),
      _Group('Másik eszköz', [
        _Row(
          leading: VelaSvgIcon(VelaIcons.phone, size: 18, color: c.textSecondary),
          title: 'Telefon párosítása',
          text: 'Kódot mutat: a telefon a Belépés QR-kóddal pontban olvassa be, és jelszó nélkül belép.',
          trailing: _Button(label: 'Kód mutatása', icon: VelaIcons.qr, onPressed: () => _showGrant(context, ref)),
        ),
        _Row(
          leading: VelaSvgIcon(VelaIcons.check, size: 18, color: c.textSecondary),
          title: 'Másik eszköz jóváhagyása',
          text: 'Egy másik gép kódot mutat a párosításhoz: írd be ide, és hagyd jóvá.',
          trailing: _Button(label: 'Kód beírása', onPressed: () => _approve(context, ref)),
        ),
      ]),
      Align(
        alignment: Alignment.centerLeft,
        child: _Button(label: 'Kijelentkezés', icon: VelaIcons.logout, danger: true, onPressed: () => ref.read(sessionProvider.notifier).logout()),
      ),
    ]);
  }

  static String _ago(DateTime t) {
    final d = DateTime.now().difference(t.toLocal());
    if (d.inMinutes < 1) return 'most';
    if (d.inMinutes < 60) return '${d.inMinutes} perce';
    if (d.inHours < 24) return '${d.inHours} órája';
    return '${d.inDays} napja';
  }
}

class _Button extends StatelessWidget {
  const _Button({required this.label, this.icon, this.onPressed, this.danger = false});
  final String label;
  final VelaIcons? icon;
  final VoidCallback? onPressed;
  final bool danger;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final fg = danger ? const Color(0xFFFCA5A5) : c.textPrimary;
    return OutlinedButton(
      onPressed: onPressed,
      style: OutlinedButton.styleFrom(
        foregroundColor: fg,
        side: BorderSide(color: danger ? c.statusDanger.withValues(alpha: 0.5) : c.borderDefault),
        shape: const StadiumBorder(),
        padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s4, vertical: VelaSpace.s3),
      ),
      child: Row(mainAxisSize: MainAxisSize.min, children: [
        if (icon != null) ...[VelaSvgIcon(icon!, size: 14, color: fg), const SizedBox(width: VelaSpace.s2)],
        Text(label, style: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w600)),
      ]),
    );
  }
}

Future<void> _dialog(BuildContext context, Widget child) => showDialog<void>(
      context: context,
      barrierColor: const Color(0xB3000000),
      builder: (context) => Dialog(
        backgroundColor: Colors.transparent,
        elevation: 0,
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 460),
          child: GlassPanel(radius: 24, padding: const EdgeInsets.all(28), tint: const Color(0xF20E0E12), child: child),
        ),
      ),
    );

Future<void> _showGrant(BuildContext context, WidgetRef ref) => _dialog(context, const _GrantView());

/// Kód egy másik eszköznek (a telefon a belépésnél olvassa be).
class _GrantView extends ConsumerStatefulWidget {
  const _GrantView();

  @override
  ConsumerState<_GrantView> createState() => _GrantViewState();
}

class _GrantViewState extends ConsumerState<_GrantView> {
  PairCode? _code;
  String? _error;
  String? _usedBy;
  Timer? _poll;

  @override
  void initState() {
    super.initState();
    _new();
  }

  @override
  void dispose() {
    _poll?.cancel();
    super.dispose();
  }

  Future<void> _new() async {
    _poll?.cancel();
    setState(() {
      _code = null;
      _error = null;
    });
    try {
      final code = await ref.read(apiProvider).createPairGrant();
      if (!mounted) return;
      setState(() => _code = code);
      _poll = Timer.periodic(const Duration(seconds: 2), (_) => _check());
    } on ApiException catch (e) {
      if (mounted) setState(() => _error = e.message);
    }
  }

  Future<void> _check() async {
    final code = _code;
    if (code == null) return;
    if (DateTime.now().isAfter(code.expiresAt)) {
      unawaited(_new());
      return;
    }
    try {
      final st = await ref.read(apiProvider).pairGrantStatus(code.code);
      if (st.used && mounted) {
        _poll?.cancel();
        setState(() => _usedBy = st.deviceName ?? 'egy új eszköz');
        ref.invalidate(mySessionsProvider);
      }
    } on ApiException {
      // A következő körben újra.
    }
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final session = ref.watch(sessionProvider).value;
    final server = session is LoggedIn ? session.client.baseUrl.toString() : '';
    final code = _code;
    return Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Text('Telefon párosítása', style: VelaTypography.title.copyWith(color: c.textPrimary)),
      const SizedBox(height: VelaSpace.s2),
      Text('A telefonon: Belépés → QR-kóddal. A kód egyszer használható, 2 percig érvényes.', style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
      const SizedBox(height: VelaSpace.s5),
      Center(
        child: Container(
          width: 210,
          height: 210,
          padding: const EdgeInsets.all(12),
          decoration: BoxDecoration(color: Colors.white, borderRadius: BorderRadius.circular(16)),
          child: _usedBy != null
              ? Center(child: VelaSvgIcon(VelaIcons.check, size: 80, color: c.statusSuccess, strokeWidth: 2.4))
              : code == null
                  ? Center(child: _error == null ? const CircularProgressIndicator(strokeWidth: 2, color: Colors.black54) : const SizedBox())
                  : QrImageView(
                      data: Uri(scheme: 'vela', host: 'login', queryParameters: {'code': code.code, 'server': server}).toString(),
                      padding: EdgeInsets.zero,
                      semanticsLabel: 'Belépési QR-kód',
                    ),
        ),
      ),
      const SizedBox(height: VelaSpace.s4),
      Center(
        child: Text(
          _usedBy != null ? 'Belépett: $_usedBy' : (code == null ? (_error ?? '') : formatPairCode(code.code)),
          style: _usedBy != null || code == null
              ? VelaTypography.body.copyWith(color: _usedBy != null ? c.statusSuccessText : const Color(0xFFFCA5A5))
              : VelaTypography.mono.copyWith(fontSize: 24, letterSpacing: 6, color: c.textPrimary),
        ),
      ),
      const SizedBox(height: VelaSpace.s5),
      Row(mainAxisAlignment: MainAxisAlignment.end, children: [
        if (_usedBy == null) _Button(label: 'Új kód', icon: VelaIcons.refresh, onPressed: _new),
        const SizedBox(width: VelaSpace.s2),
        _Button(label: 'Bezárás', onPressed: () => Navigator.of(context).pop()),
      ]),
    ]);
  }
}

Future<void> _approve(BuildContext context, WidgetRef ref) => _dialog(context, const _ApproveView());

/// Egy másik eszköz kérésének jóváhagyása a kódja alapján.
class _ApproveView extends ConsumerStatefulWidget {
  const _ApproveView();

  @override
  ConsumerState<_ApproveView> createState() => _ApproveViewState();
}

class _ApproveViewState extends ConsumerState<_ApproveView> {
  final _code = TextEditingController();
  String? _error;
  PairRequestInfo? _info;
  bool _busy = false;

  String get _digits => _code.text.replaceAll(RegExp(r'\D'), '');

  @override
  void dispose() {
    _code.dispose();
    super.dispose();
  }

  Future<void> _lookup() async {
    if (_digits.length != 6) {
      setState(() => _error = 'A kód 6 számjegy.');
      return;
    }
    setState(() => _busy = true);
    try {
      final info = await ref.read(apiProvider).pairRequestInfo(_digits);
      if (mounted) setState(() => _info = info);
    } on ApiException catch (e) {
      if (mounted) setState(() => _error = e.message);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _decide(bool approve) async {
    setState(() => _busy = true);
    try {
      await ref.read(apiProvider).decidePairRequest(_digits, approve: approve);
      ref.invalidate(mySessionsProvider);
      ref.read(toastProvider.notifier).show(approve ? 'Jóváhagyva' : 'Elutasítva', detail: _info?.deviceName);
      if (mounted) Navigator.of(context).pop();
    } on ApiException catch (e) {
      if (mounted) setState(() => _error = e.message);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final info = _info;
    return Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Text('Másik eszköz jóváhagyása', style: VelaTypography.title.copyWith(color: c.textPrimary)),
      const SizedBox(height: VelaSpace.s2),
      Text('A belépni kívánó eszköz a párosításnál 6 számjegyű kódot mutat.', style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
      const SizedBox(height: VelaSpace.s5),
      if (info == null)
        VelaField(
          label: 'Kód',
          controller: _code,
          hint: '482 913',
          mono: true,
          autofocus: true,
          error: _error,
          inputFormatters: [digitsOnly],
          onChanged: (_) => setState(() => _error = null),
          onSubmitted: (_) => _lookup(),
        )
      else ...[
        Text('Ez az eszköz szeretne belépni a fiókodba:', style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
        const SizedBox(height: VelaSpace.s2),
        Text(info.deviceName, style: VelaTypography.titleSm.copyWith(color: c.textPrimary)),
        if (info.client != null) Text(info.client!, maxLines: 2, overflow: TextOverflow.ellipsis, style: VelaTypography.meta.copyWith(color: c.textMuted)),
        if (_error != null) FieldErrorWave(_error!),
      ],
      const SizedBox(height: VelaSpace.s6),
      Row(mainAxisAlignment: MainAxisAlignment.end, children: [
        if (info == null) ...[
          _Button(label: 'Mégse', onPressed: () => Navigator.of(context).pop()),
          const SizedBox(width: VelaSpace.s2),
          _Button(label: 'Tovább', onPressed: _busy ? null : _lookup),
        ] else ...[
          _Button(label: 'Elutasítás', danger: true, onPressed: _busy ? null : () => _decide(false)),
          const SizedBox(width: VelaSpace.s2),
          _Button(label: 'Jóváhagyás', icon: VelaIcons.check, onPressed: _busy ? null : () => _decide(true)),
        ],
      ]),
    ]);
  }
}

class _About extends ConsumerWidget {
  const _About();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final info = ref.watch(serverInfoProvider).value;
    return _Group('Névjegy', [
      const _Row(title: 'Vela Windowsra', text: '$velaVersion · audiofil lejátszó: bit-perfect WASAPI kizárólagos mód és ASIO, natív DSD, hézagmentes lejátszás'),
      if (info != null) _Row(title: 'Szerver', text: '${info.name} · Vela ${info.version} · ${info.library.tracks} szám'),
      _Row(
        title: 'Nyílt forrású összetevők',
        text: 'A felhasznált könyvtárak és licencük.',
        trailing: _Button(
          label: 'Licencek',
          onPressed: () => showLicensePage(context: context, applicationName: 'Vela', applicationVersion: velaVersion),
        ),
      ),
      Padding(
        padding: const EdgeInsets.symmetric(vertical: VelaSpace.s3),
        child: Text('Kijelentkezéskor a token törlődik erről a gépről.', style: VelaTypography.meta.copyWith(color: c.textMuted)),
      ),
    ]);
  }
}
