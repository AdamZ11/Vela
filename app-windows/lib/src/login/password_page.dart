import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_ui/vela_ui.dart';

import '../server/session.dart';
import '../ui/widgets.dart';
import 'login_background.dart';

/// Jelszócsere. Ideiglenes jelszóval belépve kötelező (ekkor teljes képernyő), a
/// Beállításokból párbeszédablakban nyílik.
class PasswordForm extends ConsumerStatefulWidget {
  const PasswordForm({super.key, required this.forced, this.onDone});

  /// Ideiglenes jelszó: nincs „Mégse”, csak kijelentkezés.
  final bool forced;
  final VoidCallback? onDone;

  @override
  ConsumerState<PasswordForm> createState() => _PasswordFormState();
}

class _PasswordFormState extends ConsumerState<PasswordForm> {
  final _current = TextEditingController();
  final _next = TextEditingController();
  final _again = TextEditingController();
  String? _currentError;
  String? _nextError;
  String? _againError;
  bool _busy = false;

  @override
  void dispose() {
    _current.dispose();
    _next.dispose();
    _again.dispose();
    super.dispose();
  }

  Future<void> _save() async {
    setState(() {
      _currentError = _current.text.isEmpty ? 'Írd be a jelenlegi jelszót.' : null;
      _nextError = _next.text.length < 8 ? 'Legalább 8 karakter legyen.' : null;
      _againError = _nextError == null && _again.text != _next.text ? 'A két jelszó nem egyezik.' : null;
    });
    if (_currentError != null || _nextError != null || _againError != null) return;
    setState(() => _busy = true);
    try {
      await ref.read(apiProvider).changePassword(_current.text, _next.text);
      ref.read(sessionProvider.notifier).passwordChanged();
      ref.read(toastProvider.notifier).show('Jelszó megváltoztatva', detail: 'A többi eszközödön újra be kell lépni.');
      widget.onDone?.call();
    } on ApiException catch (e) {
      if (!mounted) return;
      setState(() {
        switch (e.code) {
          case 'wrong_password':
            _currentError = e.message;
          case 'weak_password' || 'same_password':
            _nextError = e.message;
          default:
            _currentError = e.message;
        }
      });
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        Text('Jelszócsere', style: VelaTypography.h2.copyWith(color: c.textPrimary)),
        const SizedBox(height: VelaSpace.s1),
        Text(
          widget.forced ? 'Ideiglenes jelszóval léptél be. Válassz egy sajátot.' : 'A többi eszközödön a csere után újra be kell lépni.',
          style: VelaTypography.body.copyWith(color: c.textSecondary),
        ),
        const SizedBox(height: VelaSpace.s6),
        VelaField(label: widget.forced ? 'Ideiglenes jelszó' : 'Jelenlegi jelszó', controller: _current, obscure: true, autofocus: true, error: _currentError),
        const SizedBox(height: VelaSpace.s4),
        VelaField(label: 'Új jelszó', controller: _next, obscure: true, error: _nextError, hint: 'legalább 8 karakter'),
        const SizedBox(height: VelaSpace.s4),
        VelaField(label: 'Új jelszó még egyszer', controller: _again, obscure: true, error: _againError, onSubmitted: (_) => _save()),
        const SizedBox(height: VelaSpace.s6),
        WideButton(label: 'Jelszó mentése', busy: _busy, onPressed: _save),
        const SizedBox(height: VelaSpace.s3),
        WideButton(
          label: widget.forced ? 'Kijelentkezés' : 'Mégse',
          primary: false,
          onPressed: widget.forced ? () => ref.read(sessionProvider.notifier).logout() : () => Navigator.of(context).maybePop(),
        ),
      ],
    );
  }
}

/// Kötelező jelszócsere teljes képernyőn.
class ForcedPasswordPage extends StatelessWidget {
  const ForcedPasswordPage({super.key});

  @override
  Widget build(BuildContext context) => Scaffold(
        backgroundColor: context.vela.backgroundBase,
        body: Stack(fit: StackFit.expand, children: [
          const LoginBackground(),
          Center(
            child: SingleChildScrollView(
              padding: const EdgeInsets.all(24),
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 440),
                child: const GlassPanel(radius: 24, padding: EdgeInsets.all(32), child: PasswordForm(forced: true)),
              ),
            ),
          ),
        ]),
      );
}

/// Jelszócsere párbeszédablakban (Beállítások).
Future<void> showPasswordDialog(BuildContext context) => showDialog<void>(
      context: context,
      barrierColor: const Color(0xB3000000),
      builder: (context) => Dialog(
        backgroundColor: Colors.transparent,
        elevation: 0,
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 440),
          child: GlassPanel(
            radius: 24,
            padding: const EdgeInsets.all(32),
            tint: const Color(0xF20E0E12),
            child: PasswordForm(forced: false, onDone: () => Navigator.of(context).pop()),
          ),
        ),
      ),
    );
