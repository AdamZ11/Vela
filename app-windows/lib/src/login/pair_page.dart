import 'dart:async';
import 'dart:math' as math;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:qr_flutter/qr_flutter.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_ui/vela_ui.dart';

import '../server/session.dart';
import '../ui/widgets.dart';
import 'login_background.dart';

/// A QR-kód tartalma: a telefon ebből tudja, melyik szerver melyik kérését hagyja jóvá.
String pairQrPayload(Uri server, String code) =>
    Uri(scheme: 'vela', host: 'pair', queryParameters: {'code': code, 'server': server.toString()}).toString();

/// QR-párosítás: a gép kódot kér, egy bejelentkezett telefon beolvassa és jóváhagyja, a gép
/// jelszó nélkül belép.
class PairPage extends ConsumerStatefulWidget {
  const PairPage({super.key, required this.server, required this.serverName, this.pollEvery = const Duration(seconds: 2)});

  final Uri server;
  final String serverName;
  final Duration pollEvery;

  @override
  ConsumerState<PairPage> createState() => _PairPageState();
}

enum _Phase { loading, waiting, approved, rejected, failed }

class _PairPageState extends ConsumerState<PairPage> {
  late final VelaClient _client = ref.read(clientFactoryProvider)(widget.server);
  PairRequest? _request;
  _Phase _phase = _Phase.loading;
  String? _error;
  Timer? _poll;
  Timer? _tick;
  bool _claiming = false;

  @override
  void initState() {
    super.initState();
    _newCode();
    _tick = Timer.periodic(const Duration(seconds: 1), (_) {
      if (mounted) setState(() {});
    });
  }

  @override
  void dispose() {
    _poll?.cancel();
    _tick?.cancel();
    super.dispose();
  }

  Future<void> _newCode() async {
    _poll?.cancel();
    setState(() {
      _phase = _Phase.loading;
      _error = null;
    });
    try {
      final r = await _client.createPairRequest(deviceName: ref.read(deviceNameProvider));
      if (!mounted) return;
      setState(() {
        _request = r;
        _phase = _Phase.waiting;
      });
      _poll = Timer.periodic(widget.pollEvery, (_) => _claim());
    } on ApiException catch (e) {
      if (!mounted) return;
      setState(() {
        _phase = _Phase.failed;
        _error = e.isNetwork ? 'A szerver nem érhető el.' : e.message;
      });
    }
  }

  Future<void> _claim() async {
    final r = _request;
    if (r == null || _claiming || _phase != _Phase.waiting) return;
    if (DateTime.now().isAfter(r.expiresAt)) {
      // Lejárt: magától újat kér.
      unawaited(_newCode());
      return;
    }
    _claiming = true;
    try {
      final result = await _client.claimPairRequest(r);
      if (!mounted) return;
      switch (result) {
        case PairPending():
          break;
        case PairApproved(:final login):
          _poll?.cancel();
          setState(() => _phase = _Phase.approved);
          await Future<void>.delayed(const Duration(milliseconds: 700));
          if (!mounted) return;
          await ref.read(sessionProvider.notifier).paired(_client, login, serverName: widget.serverName);
          if (mounted) Navigator.of(context).popUntil((route) => route.isFirst);
        case PairRejected():
          _poll?.cancel();
          setState(() => _phase = _Phase.rejected);
        case PairExpired():
          unawaited(_newCode());
      }
    } on ApiException {
      // Átmeneti hiba: a következő körben újra próbálja.
    } finally {
      _claiming = false;
    }
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final r = _request;
    final left = r == null ? Duration.zero : r.expiresAt.difference(DateTime.now());
    final secs = math.max(0, left.inSeconds);
    final status = switch (_phase) {
      _Phase.loading => 'Kód kérése…',
      _Phase.waiting => 'Érvényes még ${secs ~/ 60}:${(secs % 60).toString().padLeft(2, '0')} · egyszer használható',
      _Phase.approved => 'Jóváhagyva – belépés…',
      _Phase.rejected => 'A telefonon elutasították. Kérj új kódot.',
      _Phase.failed => _error ?? 'Nem sikerült kódot kérni.',
    };
    final statusColor = switch (_phase) {
      _Phase.approved => c.statusSuccessText,
      _Phase.rejected || _Phase.failed => const Color(0xFFFCA5A5),
      _ => c.textSecondary,
    };

    return Scaffold(
      backgroundColor: c.backgroundBase,
      body: Stack(
        fit: StackFit.expand,
        children: [
          const LoginBackground(),
          Center(
            child: SingleChildScrollView(
              padding: const EdgeInsets.all(24),
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 680),
                child: GlassPanel(
                  radius: 24,
                  padding: const EdgeInsets.all(32),
                  child: Wrap(
                    spacing: 32,
                    runSpacing: 24,
                    crossAxisAlignment: WrapCrossAlignment.center,
                    children: [
                      _QrFrame(
                        data: r == null ? null : pairQrPayload(widget.server, r.code),
                        spinning: _phase == _Phase.waiting,
                        done: _phase == _Phase.approved,
                      ),
                      ConstrainedBox(
                        constraints: const BoxConstraints(maxWidth: 330),
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Text('Párosítás a telefonnal', style: VelaTypography.title.copyWith(color: c.textPrimary)),
                            const SizedBox(height: VelaSpace.s2),
                            Text('Belépés jelszó nélkül, egy már bejelentkezett telefonnal. Szerver: ${widget.serverName}.',
                                style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
                            const SizedBox(height: VelaSpace.s4),
                            const _Step(1, 'Nyisd meg a Vela appot a telefonodon.'),
                            const _Step(2, 'Beállítások → Másik eszköz párosítása.'),
                            const _Step(3, 'Olvasd be ezt a kódot, és hagyd jóvá.'),
                            const SizedBox(height: VelaSpace.s4),
                            Semantics(
                              label: 'Párosítási kód: ${r?.code.split('').join(' ') ?? ''}',
                              child: ExcludeSemantics(
                                child: Text(r == null ? '––– –––' : formatPairCode(r.code),
                                    style: VelaTypography.mono.copyWith(fontSize: 26, letterSpacing: 6, color: c.textPrimary)),
                              ),
                            ),
                            const SizedBox(height: VelaSpace.s1),
                            Text(status, style: VelaTypography.meta.copyWith(color: statusColor)),
                            const SizedBox(height: VelaSpace.s5),
                            Wrap(spacing: VelaSpace.s2, runSpacing: VelaSpace.s2, children: [
                              _SmallButton(label: 'Új kód', icon: VelaIcons.refresh, onPressed: _phase == _Phase.approved ? null : _newCode),
                              _SmallButton(label: 'Vissza a jelszóhoz', onPressed: () => Navigator.of(context).maybePop()),
                            ]),
                          ],
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _Step extends StatelessWidget {
  const _Step(this.n, this.text);
  final int n;
  final String text;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Padding(
      padding: const EdgeInsets.only(bottom: VelaSpace.s2),
      child: Row(
        children: [
          Container(
            width: 22,
            height: 22,
            alignment: Alignment.center,
            decoration: const BoxDecoration(shape: BoxShape.circle, color: Color(0x1FFFFFFF)),
            child: Text('$n', style: VelaTypography.caption.copyWith(color: c.textPrimary)),
          ),
          const SizedBox(width: VelaSpace.s3),
          Expanded(child: Text(text, style: VelaTypography.bodySm.copyWith(color: c.textPrimary))),
        ],
      ),
    );
  }
}

class _SmallButton extends StatelessWidget {
  const _SmallButton({required this.label, this.icon, this.onPressed});
  final String label;
  final VelaIcons? icon;
  final VoidCallback? onPressed;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return OutlinedButton(
      onPressed: onPressed,
      style: OutlinedButton.styleFrom(
        foregroundColor: c.textPrimary,
        side: BorderSide(color: c.borderDefault),
        shape: const StadiumBorder(),
        padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s4, vertical: VelaSpace.s3),
      ),
      child: Row(mainAxisSize: MainAxisSize.min, children: [
        if (icon != null) ...[VelaSvgIcon(icon!, size: 15, color: c.textPrimary), const SizedBox(width: VelaSpace.s2)],
        Text(label, style: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w600)),
      ]),
    );
  }
}

/// A QR-kód fehér kártyán, körülötte a várakozás alatt forgó spektrumkeret; siker után pipa.
class _QrFrame extends StatefulWidget {
  const _QrFrame({required this.data, required this.spinning, required this.done});
  final String? data;
  final bool spinning;
  final bool done;

  @override
  State<_QrFrame> createState() => _QrFrameState();
}

class _QrFrameState extends State<_QrFrame> with SingleTickerProviderStateMixin {
  late final _spin = AnimationController(vsync: this, duration: const Duration(seconds: 4));

  @override
  void initState() {
    super.initState();
    _sync();
  }

  @override
  void didUpdateWidget(_QrFrame old) {
    super.didUpdateWidget(old);
    _sync();
  }

  void _sync() {
    final reduce = WidgetsBinding.instance.platformDispatcher.accessibilityFeatures.disableAnimations;
    if (widget.spinning && !reduce) {
      if (!_spin.isAnimating) _spin.repeat();
    } else {
      _spin.stop();
    }
  }

  @override
  void dispose() {
    _spin.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final colors = [c.brandAmber, c.brandCoral, c.brandPink, c.brandViolet, c.brandAmber];
    return AnimatedBuilder(
      animation: _spin,
      builder: (context, child) => Container(
        width: 232,
        height: 232,
        padding: const EdgeInsets.all(3),
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(20),
          gradient: SweepGradient(colors: colors, transform: GradientRotation(_spin.value * 2 * math.pi)),
        ),
        child: child,
      ),
      child: Container(
        decoration: BoxDecoration(color: Colors.white, borderRadius: BorderRadius.circular(17)),
        padding: const EdgeInsets.all(14),
        child: AnimatedSwitcher(
          duration: VelaMotion.slow,
          child: widget.done
              ? Center(key: const ValueKey('kesz'), child: VelaSvgIcon(VelaIcons.check, size: 96, color: c.statusSuccess, strokeWidth: 2.4))
              : widget.data == null
                  ? const Center(child: CircularProgressIndicator(strokeWidth: 2, color: Colors.black54))
                  : QrImageView(
                      key: ValueKey(widget.data),
                      data: widget.data!,
                      padding: EdgeInsets.zero,
                      backgroundColor: Colors.white,
                      semanticsLabel: 'Párosítási QR-kód',
                      eyeStyle: const QrEyeStyle(eyeShape: QrEyeShape.square, color: Color(0xFF0A0A0C)),
                      dataModuleStyle: const QrDataModuleStyle(dataModuleShape: QrDataModuleShape.square, color: Color(0xFF0A0A0C)),
                    ),
        ),
      ),
    );
  }
}
