import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

import '../server/session.dart';
import '../ui/widgets.dart';
import 'login_background.dart';
import 'pair_page.dart';

/// A helyi hálózaton hirdető szerverek (tesztben helyettesíthető).
final serverDiscoveryProvider = FutureProvider.autoDispose<List<FoundServer>>((ref) => discoverServers(timeoutMs: 2500));

/// Egy választható szerver a listában.
@immutable
final class ServerChoice {
  const ServerChoice(this.name, this.url, {this.found = false});
  final String name;
  final Uri url;

  /// A helyi hálózaton most is hirdet.
  final bool found;

  String get address => '${url.host}:${url.port}';
}

/// A belépés képernyő (L1): balra a jel, jobbra üvegkártyán az űrlap.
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

  /// A kiválasztott szerver címe; `null`: „Másik szerver címe…”.
  Uri? _selected;
  bool _manual = false;
  bool _remember = true;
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
    if (saved != null && !out.any((c) => c.url == saved)) {
      out.insert(0, ServerChoice(widget.state.serverName ?? saved.host, saved));
    }
    return out;
  }

  /// A kiválasztott szerver (és neve), vagy hibaüzenet a mező alá.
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
            remember: _remember,
          );
    } on ApiException catch (e) {
      if (!mounted) return;
      setState(() {
        switch (e.code) {
          case 'account_disabled':
            _userError = e.message;
          case _ when e.isNetwork:
            _serverError = 'A szerver nem érhető el.';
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

  Future<void> _pair(List<ServerChoice> choices) async {
    setState(() => _serverError = null);
    final server = await _server(choices);
    if (server == null || !mounted) return;
    await Navigator.of(context).push(PageRouteBuilder<void>(
      transitionDuration: VelaMotion.page,
      reverseTransitionDuration: VelaMotion.base,
      pageBuilder: (_, _, _) => PairPage(server: server.$1, serverName: server.$2),
      transitionsBuilder: (_, a, _, child) => FadeTransition(opacity: a, child: child),
    ));
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final discovery = ref.watch(serverDiscoveryProvider);
    final choices = _choices(discovery.value ?? const []);
    if (_selected == null && !_manual && choices.isNotEmpty) _selected = choices.first.url;
    if (choices.isEmpty && !_manual && discovery.hasValue) _manual = true;

    final form = GlassPanel(
      padding: const EdgeInsets.fromLTRB(32, 36, 32, 32),
      radius: 24,
      child: AutofillGroup(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          mainAxisSize: MainAxisSize.min,
          children: [
            Text('Bejelentkezés', style: VelaTypography.h2.copyWith(color: c.textPrimary)),
            const SizedBox(height: VelaSpace.s1),
            Text('Válaszd ki a szervert, majd lépj be.', style: VelaTypography.body.copyWith(color: c.textSecondary)),
            const SizedBox(height: VelaSpace.s6),
            Text('Szerver', style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
            const SizedBox(height: VelaSpace.s2),
            for (final choice in choices) ...[
              _ServerTile(
                title: choice.name,
                subtitle: choice.address,
                found: choice.found,
                selected: !_manual && choice.url == _selected,
                onTap: () => setState(() {
                  _manual = false;
                  _selected = choice.url;
                  _serverError = null;
                }),
              ),
              const SizedBox(height: VelaSpace.s2),
            ],
            if (discovery.isLoading && choices.isEmpty) ...[
              _ServerTile(title: 'Szerverek keresése a hálózaton…', searching: true, selected: false, onTap: () {}),
              const SizedBox(height: VelaSpace.s2),
            ],
            _ServerTile(
              title: 'Másik szerver címe…',
              selected: _manual,
              onTap: () => setState(() {
                _manual = true;
                _serverError = null;
              }),
            ),
            AnimatedSize(
              duration: VelaMotion.base,
              curve: VelaMotion.standard,
              child: _manual
                  ? Padding(
                      padding: const EdgeInsets.only(top: VelaSpace.s3),
                      child: VelaField(
                        label: 'A szerver címe',
                        controller: _address,
                        hint: '192.168.1.20:8080',
                        mono: true,
                        autofocus: choices.isNotEmpty,
                        error: _serverError,
                        keyboardType: TextInputType.url,
                        onChanged: (_) => setState(() => _serverError = null),
                        onSubmitted: (_) => _login(choices),
                      ),
                    )
                  : (_serverError == null ? const SizedBox(width: double.infinity) : FieldErrorWave(_serverError!, key: ValueKey(_serverError))),
            ),
            const SizedBox(height: VelaSpace.s5),
            VelaField(
              label: 'Felhasználónév',
              controller: _username,
              error: _userError,
              autofocus: _username.text.isEmpty && !_manual,
              autofillHints: const [AutofillHints.username],
              onChanged: (_) => setState(() => _userError = null),
              onSubmitted: (_) => _passwordFocus.requestFocus(),
            ),
            const SizedBox(height: VelaSpace.s4),
            VelaField(
              label: 'Jelszó',
              controller: _password,
              focusNode: _passwordFocus,
              obscure: true,
              autofocus: _username.text.isNotEmpty,
              error: _passwordError,
              autofillHints: const [AutofillHints.password],
              onChanged: (_) => setState(() => _passwordError = null),
              onSubmitted: (_) => _login(choices),
            ),
            const SizedBox(height: VelaSpace.s4),
            _Remember(value: _remember, onChanged: (v) => setState(() => _remember = v)),
            const SizedBox(height: VelaSpace.s5),
            WideButton(label: 'Belépés', busy: _busy, onPressed: () => _login(choices)),
            Padding(
              padding: const EdgeInsets.symmetric(vertical: VelaSpace.s3),
              child: Center(child: Text('vagy', style: VelaTypography.meta.copyWith(color: c.textMuted))),
            ),
            WideButton(label: 'Párosítás QR-kóddal a mobilról', icon: VelaIcons.qr, primary: false, onPressed: _busy ? null : () => _pair(choices)),
          ],
        ),
      ),
    );

    return Scaffold(
      backgroundColor: c.backgroundBase,
      body: Stack(
        fit: StackFit.expand,
        children: [
          const LoginBackground(),
          LayoutBuilder(builder: (context, box) {
            final wide = box.maxWidth >= 1000;
            final card = ConstrainedBox(constraints: const BoxConstraints(maxWidth: 440), child: form);
            return SingleChildScrollView(
              child: ConstrainedBox(
                constraints: BoxConstraints(minHeight: box.maxHeight),
                child: Padding(
                  padding: EdgeInsets.symmetric(horizontal: wide ? 72 : 24, vertical: 40),
                  child: wide
                      ? Row(
                          children: [
                            const Expanded(child: _Brand()),
                            const SizedBox(width: 48),
                            card,
                            const SizedBox(width: 72),
                          ],
                        )
                      : Column(children: [const VelaLogo(height: 32), const SizedBox(height: 32), card]),
                ),
              ),
            );
          }),
        ],
      ),
    );
  }
}

class _Brand extends StatelessWidget {
  const _Brand();

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return SizedBox(
      height: 640,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          const VelaLogo(height: 34),
          const Spacer(),
          const VelaMark(height: 120),
          const SizedBox(height: VelaSpace.s8),
          Text(
            'FLAC, DSD, AIFF és ALAC bit-perfect\nlejátszás, a saját szervereden.',
            style: VelaTypography.title.copyWith(color: c.textPrimary, fontWeight: FontWeight.w500, height: 1.35),
          ),
          const SizedBox(height: VelaSpace.s4),
          const Wrap(spacing: VelaSpace.s2, children: [
            FormatTag('Hi-Res', tone: TagTone.hiRes),
            FormatTag('DSD512', tone: TagTone.dsd),
            FormatTag('bit-perfect', tone: TagTone.success),
          ]),
          const SizedBox(height: VelaSpace.s10),
        ],
      ),
    );
  }
}

class _ServerTile extends StatefulWidget {
  const _ServerTile({required this.title, this.subtitle, this.found = false, this.searching = false, required this.selected, required this.onTap});
  final String title;
  final String? subtitle;
  final bool found;
  final bool searching;
  final bool selected;
  final VoidCallback onTap;

  @override
  State<_ServerTile> createState() => _ServerTileState();
}

class _ServerTileState extends State<_ServerTile> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final accent = c.actionAccent;
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: Semantics(
        button: true,
        selected: widget.selected,
        label: [widget.title, widget.subtitle].whereType<String>().join(', '),
        child: GestureDetector(
          onTap: widget.searching ? null : widget.onTap,
          child: AnimatedContainer(
            duration: VelaMotion.fast,
            padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s4, vertical: VelaSpace.s3),
            decoration: BoxDecoration(
              color: widget.selected ? accent.withValues(alpha: 0.08) : (_hover ? const Color(0x0FFFFFFF) : const Color(0x33000000)),
              borderRadius: BorderRadius.circular(VelaRadius.control),
              border: Border.all(color: widget.selected ? accent.withValues(alpha: 0.8) : c.borderSubtle),
            ),
            child: Row(
              children: [
                if (widget.searching)
                  SizedBox.square(dimension: 16, child: CircularProgressIndicator(strokeWidth: 1.6, color: c.textSecondary))
                else
                  AnimatedContainer(
                    duration: VelaMotion.fast,
                    width: 18,
                    height: 18,
                    decoration: BoxDecoration(
                      shape: BoxShape.circle,
                      border: Border.all(color: widget.selected ? accent : c.textMuted, width: widget.selected ? 5 : 1.5),
                    ),
                  ),
                const SizedBox(width: VelaSpace.s3),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(widget.title,
                          style: VelaTypography.body.copyWith(
                            fontWeight: widget.subtitle != null ? FontWeight.w600 : FontWeight.w400,
                            color: widget.subtitle != null ? c.textPrimary : c.textSecondary,
                          )),
                      if (widget.subtitle != null) Text(widget.subtitle!, style: VelaTypography.mono.copyWith(color: c.textSecondary)),
                    ],
                  ),
                ),
                if (widget.found)
                  Row(mainAxisSize: MainAxisSize.min, children: [
                    StatusDot(color: c.statusSuccess, size: 6),
                    const SizedBox(width: 6),
                    Text('megtalálva', style: VelaTypography.meta.copyWith(color: c.statusSuccessText, fontWeight: FontWeight.w600)),
                  ]),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _Remember extends StatelessWidget {
  const _Remember({required this.value, required this.onChanged});
  final bool value;
  final ValueChanged<bool> onChanged;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return MergeSemantics(
      child: Row(
        children: [
          SizedBox.square(
            dimension: 20,
            child: Checkbox(
              value: value,
              onChanged: (v) => onChanged(v ?? false),
              activeColor: c.actionAccent,
              checkColor: c.actionOnAccent,
              side: BorderSide(color: c.textMuted, width: 1.5),
              shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(4)),
            ),
          ),
          const SizedBox(width: VelaSpace.s3),
          Flexible(
            child: GestureDetector(
              onTap: () => onChanged(!value),
              child: Text(
                'Maradjak bejelentkezve ezen a gépen',
                overflow: TextOverflow.ellipsis,
                style: VelaTypography.body.copyWith(color: c.textPrimary, fontWeight: FontWeight.w500),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

/// A beírt szöveg csak számjegy lehet (párosítási kód).
final digitsOnly = FilteringTextInputFormatter.allow(RegExp(r'[0-9 ]'));
