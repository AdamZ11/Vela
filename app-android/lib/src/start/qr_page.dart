/// QR-kód beolvasása. Két helyzetben:
/// - belépés: a Windows app vagy a webes admin „Másik eszköz párosítása” kódja
///   (`vela://login?code=…&server=…`) → a telefon belép;
/// - jóváhagyás (bejelentkezve): egy Windows gép belépési kérése (`vela://pair?code=…`) →
///   a telefon megmutatja a gép nevét, és jóváhagyod.
library;

import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:mobile_scanner/mobile_scanner.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../widgets.dart';

/// A QR-kód tartalma: `vela://login` vagy `vela://pair`, a kód és a szerver címe.
@immutable
final class VelaQr {
  const VelaQr(this.kind, this.code, this.server);
  final String kind;
  final String code;
  final Uri? server;

  static VelaQr? parse(String? raw) {
    final u = raw == null ? null : Uri.tryParse(raw.trim());
    if (u == null || u.scheme != 'vela' || (u.host != 'login' && u.host != 'pair')) return null;
    final code = (u.queryParameters['code'] ?? '').replaceAll(RegExp(r'\D'), '');
    if (code.length != 6) return null;
    final server = u.queryParameters['server'];
    return VelaQr(u.host, code, server == null ? null : parseServerAddress(server));
  }
}

/// Azonos szerver-e (a cím alakja eltérhet: záró perjel, alapértelmezett port).
bool sameServer(Uri a, Uri b) => a.host.toLowerCase() == b.host.toLowerCase() && a.port == b.port;

class QrPage extends ConsumerStatefulWidget {
  const QrPage.login({super.key, this.server, this.serverName}) : approve = false;
  const QrPage.approve({super.key})
      : approve = true,
        server = null,
        serverName = null;

  final bool approve;

  /// Belépéskor a kiválasztott szerver (a kézi kódhoz).
  final Uri? server;
  final String? serverName;

  @override
  ConsumerState<QrPage> createState() => _QrPageState();
}

class _QrPageState extends ConsumerState<QrPage> {
  final _scanner = MobileScannerController(formats: const [BarcodeFormat.qrCode], detectionSpeed: DetectionSpeed.noDuplicates);
  bool _busy = false;
  String? _error;

  @override
  void dispose() {
    _scanner.dispose();
    super.dispose();
  }

  void _detected(BarcodeCapture capture) {
    if (_busy) return;
    for (final b in capture.barcodes) {
      final qr = VelaQr.parse(b.rawValue);
      if (qr != null) {
        _handle(qr);
        return;
      }
    }
    setState(() => _error = 'Ez nem Vela-kód.');
  }

  Future<void> _handle(VelaQr qr) async {
    if (widget.approve && qr.kind == 'login') {
      setState(() => _error = 'Ez egy új eszköz belépési kódja; azzal az eszközzel olvasd be, amelyiket be akarod léptetni.');
      return;
    }
    if (!widget.approve && qr.kind == 'pair') {
      setState(() => _error = 'Ez egy Windows gép kérése: egy már bejelentkezett telefonnal hagyhatod jóvá. Belépéshez a „Másik eszköz párosítása” kódját olvasd be.');
      return;
    }
    HapticFeedback.mediumImpact();
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      if (widget.approve) {
        await _approve(qr);
      } else {
        await _login(qr);
      }
    } on ApiException catch (e) {
      if (mounted) {
        setState(() => _error = switch (e.status) {
              404 || 410 => 'A kód lejárt vagy már felhasználták. Kérj újat.',
              _ when e.isNetwork => 'A szerver nem érhető el.',
              _ => e.message,
            });
      }
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _login(VelaQr qr) async {
    final server = qr.server ?? widget.server;
    if (server == null) {
      setState(() => _error = 'Előbb válassz szervert a belépés oldalon.');
      return;
    }
    final client = ref.read(clientFactoryProvider)(server);
    final health = await client.health();
    final result = await client.redeemPairCode(qr.code, deviceName: ref.read(deviceNameProvider));
    await ref.read(sessionProvider.notifier).paired(client, result, serverName: health.name);
    if (mounted) Navigator.of(context).popUntil((r) => r.isFirst);
  }

  Future<void> _approve(VelaQr qr) async {
    final session = ref.read(sessionProvider).value;
    if (session is! LoggedIn) return;
    final api = session.client;
    if (qr.server != null && !sameServer(qr.server!, api.baseUrl)) {
      setState(() => _error = 'Ez a kód egy másik szerverhez tartozik (${qr.server!.host}).');
      return;
    }
    final info = await api.pairRequestInfo(qr.code);
    if (!mounted) return;
    final approve = await showVelaSheet<bool>(context, builder: (context) => _ApproveSheet(info: info, serverName: session.serverName));
    if (approve == null) return;
    await api.decidePairRequest(qr.code, approve: approve);
    ref.read(toastProvider.notifier).show(approve ? 'Eszköz beléptetve' : 'Kérés elutasítva', detail: info.deviceName, tone: approve ? ToastTone.ok : ToastTone.info);
    if (mounted) Navigator.of(context).pop();
  }

  Future<void> _manual() async {
    final code = await showDialog<String>(context: context, builder: (_) => const _CodeDialog());
    if (code == null || !mounted) return;
    final server = widget.approve ? (ref.read(sessionProvider).value as LoggedIn?)?.client.baseUrl : widget.server;
    await _handle(VelaQr(widget.approve ? 'pair' : 'login', code, server));
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final size = MediaQuery.sizeOf(context).width - 2 * 44;
    return Scaffold(
      backgroundColor: const Color(0xFF060609),
      body: Stack(fit: StackFit.expand, children: [
        MobileScanner(
          controller: _scanner,
          onDetect: _detected,
          errorBuilder: (context, e) => ColoredBox(
            color: const Color(0xFF060609),
            child: Center(
              child: Padding(
                padding: const EdgeInsets.all(40),
                child: Text(
                  e.errorCode == MobileScannerErrorCode.permissionDenied
                      ? 'A kamerához nincs engedély. A beállításokban engedélyezheted, vagy írd be a kódot kézzel.'
                      : 'A kamera nem indult el. Írd be a kódot kézzel.',
                  textAlign: TextAlign.center,
                  style: VelaTypography.body.copyWith(color: c.textSecondary),
                ),
              ),
            ),
          ),
        ),
        // Sötétítés a keret körül.
        ColorFiltered(
          colorFilter: const ColorFilter.mode(Color(0xB3060609), BlendMode.srcOut),
          child: Stack(fit: StackFit.expand, children: [
            const ColoredBox(color: Colors.transparent),
            Center(
              child: Container(
                width: size,
                height: size,
                decoration: BoxDecoration(color: Colors.black, borderRadius: BorderRadius.circular(28)),
              ),
            ),
          ]),
        ),
        Center(
          child: Container(
            width: size,
            height: size,
            decoration: BoxDecoration(borderRadius: BorderRadius.circular(28), border: Border.all(color: const Color(0xCCFFFFFF), width: 2)),
            child: _busy ? const Center(child: CircularProgressIndicator(strokeWidth: 2)) : null,
          ),
        ),
        SafeArea(
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            const BackRow(),
            Padding(
              padding: const EdgeInsets.fromLTRB(pageMargin, 4, pageMargin, 0),
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(widget.approve ? 'Másik eszköz párosítása' : 'Kód beolvasása', style: VelaTypography.h2.copyWith(fontSize: 26, color: c.textPrimary)),
                const SizedBox(height: 6),
                Text(
                  widget.approve
                      ? 'Olvasd be a Windows app belépési képernyőjén megjelenő QR-kódot.'
                      : 'Olvasd be a Windows appban vagy a webes adminban megjelenő QR-kódot.',
                  style: VelaTypography.body.copyWith(color: c.textSecondary),
                ),
              ]),
            ),
            const Spacer(),
            if (_error != null)
              Padding(
                padding: const EdgeInsets.fromLTRB(pageMargin, 0, pageMargin, 14),
                child: GlassPanel(
                  radius: 14,
                  padding: const EdgeInsets.all(12),
                  child: Row(children: [
                    VelaSvgIcon(VelaIcons.warning, size: 18, color: c.statusWarning),
                    const SizedBox(width: 10),
                    Expanded(child: Text(_error!, style: VelaTypography.bodySm.copyWith(color: c.textPrimary))),
                  ]),
                ),
              ),
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: pageMargin),
              child: PillButton(label: 'Kód beírása kézzel', icon: VelaIcons.key, primary: false, onPressed: _busy ? null : _manual),
            ),
            Padding(
              padding: const EdgeInsets.fromLTRB(pageMargin + 8, 12, pageMargin + 8, 16),
              child: Text(
                widget.approve
                    ? 'Jóváhagyás előtt látod a gép nevét. A belépés csak akkor jön létre, ha jóváhagyod.'
                    : 'Párosításkor a másik eszköz neve megjelenik, és jóváhagyod.',
                textAlign: TextAlign.center,
                style: VelaTypography.bodySm.copyWith(color: c.textMuted),
              ),
            ),
          ]),
        ),
      ]),
    );
  }
}

class _ApproveSheet extends StatelessWidget {
  const _ApproveSheet({required this.info, required this.serverName});
  final PairRequestInfo info;
  final String serverName;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Padding(
      padding: const EdgeInsets.fromLTRB(pageMargin, 0, pageMargin, 12),
      child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Text('Beléptetés jóváhagyása', style: VelaTypography.title.copyWith(fontSize: 20, color: c.textPrimary)),
        const SizedBox(height: 14),
        GlassPanel(
          radius: 16,
          padding: const EdgeInsets.all(14),
          child: Row(children: [
            VelaSvgIcon(VelaIcons.monitor, size: 26, color: c.textPrimary),
            const SizedBox(width: 14),
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(info.deviceName, style: VelaTypography.bodyLg.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
                Text([if (info.client != null) info.client!, serverName].join(' · '), style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
              ]),
            ),
          ]),
        ),
        const SizedBox(height: 10),
        Text('Ez az eszköz a te fiókoddal lép be. Ha nem te kérted, utasítsd el.', style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
        const SizedBox(height: 18),
        PillButton(label: 'Jóváhagyás', icon: VelaIcons.check, onPressed: () => Navigator.of(context).pop(true)),
        const SizedBox(height: 10),
        PillButton(label: 'Elutasítás', primary: false, onPressed: () => Navigator.of(context).pop(false)),
      ]),
    );
  }
}

class _CodeDialog extends StatefulWidget {
  const _CodeDialog();
  @override
  State<_CodeDialog> createState() => _CodeDialogState();
}

class _CodeDialogState extends State<_CodeDialog> {
  final _code = TextEditingController();
  String? _error;

  @override
  void dispose() {
    _code.dispose();
    super.dispose();
  }

  void _ok() {
    final digits = _code.text.replaceAll(RegExp(r'\D'), '');
    if (digits.length != 6) {
      setState(() => _error = 'A kód 6 számjegy.');
      return;
    }
    Navigator.of(context).pop(digits);
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Dialog(
      backgroundColor: const Color(0xFF17171C),
      insetPadding: const EdgeInsets.symmetric(horizontal: 20),
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(24)),
      child: Padding(
        padding: const EdgeInsets.fromLTRB(22, 22, 22, 16),
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Text('Kód beírása', style: VelaTypography.title.copyWith(color: c.textPrimary)),
          const SizedBox(height: 6),
          Text('A QR-kód alatt látható 6 számjegy.', style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
          const SizedBox(height: 16),
          VelaField(
            label: 'Kód',
            controller: _code,
            autofocus: true,
            mono: true,
            hint: '000 000',
            keyboardType: TextInputType.number,
            error: _error,
            inputFormatters: [FilteringTextInputFormatter.allow(RegExp(r'[\d ]')), LengthLimitingTextInputFormatter(7)],
            onSubmitted: (_) => _ok(),
          ),
          const SizedBox(height: 16),
          Row(mainAxisAlignment: MainAxisAlignment.end, children: [
            TextButton(onPressed: () => Navigator.of(context).pop(), child: Text('Mégse', style: TextStyle(color: c.textSecondary))),
            const SizedBox(width: 6),
            FilledButton(
              onPressed: _ok,
              style: FilledButton.styleFrom(backgroundColor: c.actionPrimary, foregroundColor: c.actionOnPrimary, shape: const StadiumBorder()),
              child: const Text('Tovább'),
            ),
          ]),
        ]),
      ),
    );
  }
}
