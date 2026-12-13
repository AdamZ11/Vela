/// Belépés (mobil): a helyi hálózaton talált szerverek kártyákon (vagy kézi cím),
/// felhasználónév, jelszó; „Belépés” vagy „Belépés QR-kóddal”.
library;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

import '../platform.dart';
import '../widgets.dart';
import 'qr_page.dart';

/// A helyi hálózaton hirdető szerverek (a keresés idejére a multicast-zár be van kapcsolva).
final serverDiscoveryProvider = FutureProvider.autoDispose<List<FoundServer>>((ref) async {
  await setMulticastLock(true);
  try {
    return await discoverServers(timeoutMs: 3000);
  } finally {
    await setMulticastLock(false);
  }
});

@immutable
final class ServerChoice {
  const ServerChoice(this.name, this.url, {this.found = false});
  final String name;
  final Uri url;
  final bool found;
  String get address => '${url.host}:${url.port}';
}

class LoginPage extends ConsumerStatefulWidget {
  const LoginPage({super.key, required this.state});
  final LoggedOut state;

  @override
  ConsumerState<LoginPage> createState() => _LoginPageState();
}

class _LoginPageState extends ConsumerState<LoginPage> {
  late final _username = TextEditingController(text: widget.state.username ?? '');
  final _password = TextEditingController();
  final _address = TextEditingController();
  final _passwordFocus = FocusNode();
  Uri? _selected;
  bool _manual = false;
  bool _busy = false;
  String? _serverError;
  String? _userError;
  String? _passwordError;

  @override
  void initState() {
    super.initState();
    _selected = widget.state.server;
    if (widget.state.message != null) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) ref.read(toastProvider.notifier).show(widget.state.message!, tone: ToastTone.warn);
      });
    }
  }

  @override
  void dispose() {
    _username.dispose();
    _password.dispose();
    _address.dispose();
    _passwordFocus.dispose();
    super.dispose();
  }

  List<ServerChoice> _choices(List<FoundServer> found) {
    final out = <ServerChoice>[
      for (final f in found)
        if (parseServerAddress('${f.host}:${f.port}') case final url?) ServerChoice(f.name, url, found: true),
    ];
    final saved = widget.state.server;
    if (saved != null && !out.any((c) => c.url == saved)) out.insert(0, ServerChoice(widget.state.serverName ?? saved.host, saved));
    return out;
  }

  Future<(Uri, String)?> _server(List<ServerChoice> choices) async {
    if (!_manual) {
      final choice = choices.where((c) => c.url == _selected).firstOrNull ?? (choices.length == 1 ? choices.first : null);
      if (choice != null) return (choice.url, choice.name);
      setState(() => _serverError = 'Válassz szervert, vagy add meg a címét.');
      return null;
    }
    final url = parseServerAddress(_address.text);
    if (url == null) {
      setState(() => _serverError = 'Adj meg egy szervercímet (pl. 192.168.1.20:8080).');
      return null;
    }
    try {
      final health = await ref.read(clientFactoryProvider)(url).health();
      return (url, health.name);
    } on ApiException catch (e) {
      setState(() => _serverError = e.isNetwork ? 'Ezen a címen nem érhető el Vela-szerver.' : 'Ez nem Vela-szerver (${e.status}).');
      return null;
    }
  }

  Future<void> _login(List<ServerChoice> choices) async {
    if (_busy) return;
    FocusScope.of(context).unfocus();
    setState(() {
      _serverError = null;
      _userError = _username.text.trim().isEmpty ? 'Írd be a felhasználóneved.' : null;
      _passwordError = _password.text.isEmpty ? 'Írd be a jelszót.' : null;
      _busy = true;
    });
    try {
      final server = await _server(choices);
      if (server == null || _userError != null || _passwordError != null) return;
      await ref.read(sessionProvider.notifier).login(
            server: server.$1,
            serverName: server.$2,
            username: _username.text.trim(),
            password: _password.text,
            remember: true,
          );
    } on ApiException catch (e) {
      if (!mounted) return;
      setState(() {
        switch (e.code) {
          case 'account_disabled':
            _userError = e.message;
          case _ when e.isNetwork:
            _serverError = 'A szerver nem érhető el.';
          case 'invalid_credentials':
            _passwordError = 'Hibás felhasználónév vagy jelszó.';
          default:
            _passwordError = e.message;
        }
      });
      if (e.code == 'invalid_credentials') {
        _password.selection = TextSelection(baseOffset: 0, extentOffset: _password.text.length);
        _passwordFocus.requestFocus();
      }
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _qr(List<ServerChoice> choices) async {
    final choice = _manual ? null : (choices.where((c) => c.url == _selected).firstOrNull ?? choices.firstOrNull);
    final manual = _manual ? parseServerAddress(_address.text) : null;
    await Navigator.of(context).push(MaterialPageRoute<void>(
      builder: (_) => QrPage.login(server: choice?.url ?? manual, serverName: choice?.name),
    ));
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final discovery = ref.watch(serverDiscoveryProvider);
    final choices = _choices(discovery.value ?? const []);
    if (_selected == null && !_manual && choices.isNotEmpty) _selected = choices.first.url;
    if (choices.isEmpty && !_manual && discovery.hasValue) _manual = true;

    return Scaffold(
      backgroundColor: const Color(0xFF08080A),
      resizeToAvoidBottomInset: true,
      body: Stack(fit: StackFit.expand, children: [
        const LoginBackground(),
        SafeArea(
          child: SingleChildScrollView(
            padding: const EdgeInsets.fromLTRB(pageMargin, 18, pageMargin, 24),
            child: AutofillGroup(
              child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                const Align(alignment: Alignment.centerLeft, child: VelaLogo(height: 28)),
                const SizedBox(height: 44),
                Text('Bejelentkezés', style: VelaTypography.h1.copyWith(fontSize: 32, color: c.textPrimary)),
                const SizedBox(height: 6),
                Text('Válaszd ki a szervert, majd lépj be.', style: VelaTypography.bodyLg.copyWith(color: c.textSecondary)),
                const SizedBox(height: 26),
                Row(children: [
                  Expanded(child: Text('SZERVER', style: VelaTypography.labelCaps.copyWith(color: c.textMuted))),
                  if (discovery.isLoading)
                    const SizedBox(width: 14, height: 14, child: CircularProgressIndicator(strokeWidth: 1.6))
                  else
                    GestureDetector(
                      onTap: () => ref.invalidate(serverDiscoveryProvider),
                      child: Text('Keresés újra', style: VelaTypography.bodySm.copyWith(color: c.actionAccentText)),
                    ),
                ]),
                const SizedBox(height: 10),
                for (final ch in choices)
                  Padding(
                    padding: const EdgeInsets.only(bottom: 8),
                    child: _ServerCard(
                      choice: ch,
                      selected: !_manual && ch.url == _selected,
                      onTap: () => setState(() {
                        _manual = false;
                        _selected = ch.url;
                        _serverError = null;
                      }),
                    ),
                  ),
                if (_manual)
                  VelaField(
                    label: 'Szerver címe',
                    controller: _address,
                    hint: '192.168.1.20:8080',
                    keyboardType: TextInputType.url,
                    error: _serverError,
                    mono: true,
                    onChanged: (_) {
                      if (_serverError != null) setState(() => _serverError = null);
                    },
                  )
                else ...[
                  GestureDetector(
                    onTap: () => setState(() {
                      _manual = true;
                      _serverError = null;
                    }),
                    child: Padding(
                      padding: const EdgeInsets.symmetric(vertical: 6),
                      child: Text('Másik szerver címe…', style: VelaTypography.body.copyWith(color: c.textSecondary, decoration: TextDecoration.underline, decorationColor: c.textMuted)),
                    ),
                  ),
                  if (_serverError != null) FieldErrorWave(_serverError!),
                ],
                const SizedBox(height: 18),
                VelaField(
                  label: 'Felhasználónév',
                  controller: _username,
                  error: _userError,
                  autofillHints: const [AutofillHints.username],
                  onSubmitted: (_) => _passwordFocus.requestFocus(),
                  onChanged: (_) {
                    if (_userError != null) setState(() => _userError = null);
                  },
                ),
                const SizedBox(height: 14),
                VelaField(
                  label: 'Jelszó',
                  controller: _password,
                  focusNode: _passwordFocus,
                  obscure: true,
                  error: _passwordError,
                  autofillHints: const [AutofillHints.password],
                  onSubmitted: (_) => _login(choices),
                  onChanged: (_) {
                    if (_passwordError != null) setState(() => _passwordError = null);
                  },
                ),
                const SizedBox(height: 26),
                PillButton(label: 'Belépés', busy: _busy, onPressed: () => _login(choices)),
                const SizedBox(height: 12),
                PillButton(label: 'Belépés QR-kóddal', icon: VelaIcons.qr, primary: false, onPressed: _busy ? null : () => _qr(choices)),
              ]),
            ),
          ),
        ),
      ]),
    );
  }
}

class _ServerCard extends StatelessWidget {
  const _ServerCard({required this.choice, required this.selected, required this.onTap});
  final ServerChoice choice;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Semantics(
      selected: selected,
      button: true,
      label: '${choice.name}, ${choice.address}',
      child: GestureDetector(
        onTap: onTap,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 160),
          padding: const EdgeInsets.all(14),
          decoration: BoxDecoration(
            color: selected ? const Color(0x24FFFFFF) : const Color(0x12FFFFFF),
            borderRadius: BorderRadius.circular(16),
            border: Border.all(color: selected ? const Color(0x59FFFFFF) : const Color(0x14FFFFFF)),
          ),
          child: Row(children: [
            Container(
              width: 40,
              height: 40,
              decoration: BoxDecoration(color: const Color(0x14FFFFFF), borderRadius: BorderRadius.circular(10)),
              alignment: Alignment.center,
              child: VelaSvgIcon(VelaIcons.server, size: 20, color: c.textPrimary),
            ),
            const SizedBox(width: 12),
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(choice.name, style: VelaTypography.bodyLg.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
                Text(choice.address, style: VelaTypography.mono.copyWith(color: c.textSecondary)),
              ]),
            ),
            if (choice.found) ...[
              StatusDot(color: c.statusSuccess, size: 7),
              const SizedBox(width: 6),
              Text('megtalálva', style: VelaTypography.bodySm.copyWith(color: c.statusSuccessText)),
            ],
          ]),
        ),
      ),
    );
  }
}
