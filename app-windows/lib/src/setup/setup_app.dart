/// A telepítő képernyői (a Vela maga rajzolja őket, Borítófény stílusban): telepítés,
/// frissítés és eltávolítás. Balra a jel a lélegző csempék előtt (mint az indításkor), jobbra
/// a lépések.
library;

import 'dart:async';
import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_ui/vela_ui.dart';

import '../version.dart';
import 'installer.dart';

/// Kilépés (tesztben felülírható).
typedef ExitApp = void Function(int code);

class SetupApp extends StatelessWidget {
  const SetupApp({super.key, required this.args, required this.system, required this.source, this.exitApp = exit, this.installer});

  final SetupArgs args;
  final SystemIntegration system;

  /// A kibontott app mappája (telepítéskor ezt másoljuk).
  final String source;
  final ExitApp exitApp;
  final Installer? installer;

  @override
  Widget build(BuildContext context) => MaterialApp(
        title: 'Vela telepítő',
        debugShowCheckedModeBanner: false,
        theme: VelaTheme.dark(),
        home: SetupPage(args: args, system: system, source: source, exitApp: exitApp, installer: installer),
      );
}

enum _Stage { loading, welcome, running, done, failed, uninstall, removed }

class SetupPage extends StatefulWidget {
  const SetupPage({super.key, required this.args, required this.system, required this.source, required this.exitApp, this.installer});

  final SetupArgs args;
  final SystemIntegration system;
  final String source;
  final ExitApp exitApp;
  final Installer? installer;

  @override
  State<SetupPage> createState() => _SetupPageState();
}

class _SetupPageState extends State<SetupPage> {
  late final Installer _installer = widget.installer ?? Installer(widget.system, withoutSystem: widget.args.withoutSystem);
  var _stage = _Stage.loading;
  String _target = '';
  String? _installed;
  var _desktop = false;
  var _launch = true;
  var _removeData = false;
  InstallProgress _progress = const InstallProgress(InstallStep.copying);
  String? _error;

  SetupKind get _kind => widget.args.kind;

  @override
  void initState() {
    super.initState();
    unawaited(_prepare());
  }

  Future<void> _prepare() async {
    switch (_kind) {
      case SetupKind.uninstall:
        _target = File(Platform.resolvedExecutable).parent.path;
        setState(() => _stage = _Stage.uninstall);
      case SetupKind.update:
        _target = widget.args.target ?? await _installer.defaultTarget();
        _desktop = InstallInfo.read(Directory(_target))?.desktopShortcut ?? false;
        _run();
      case SetupKind.install:
        try {
          _target = widget.args.target ?? await _installer.defaultTarget();
        } on Object {
          _target = '${Platform.environment['LOCALAPPDATA'] ?? r'C:\'}${Platform.pathSeparator}Programs${Platform.pathSeparator}Vela';
        }
        final info = InstallInfo.read(Directory(_target));
        _installed = info?.version;
        _desktop = info?.desktopShortcut ?? false;
        if (mounted) setState(() => _stage = _Stage.welcome);
    }
  }

  Future<void> _choose() async {
    final dir = await getDirectoryPath(initialDirectory: Directory(_target).parent.path, confirmButtonText: 'Ide telepítsd');
    if (dir == null || !mounted) return;
    final target = Installer.normalizeTarget(dir);
    setState(() {
      _target = target;
      _installed = InstallInfo.read(Directory(target))?.version;
    });
  }

  void _run() {
    setState(() {
      _stage = _Stage.running;
      _error = null;
      _progress = InstallProgress(_kind == SetupKind.update && widget.args.waitPid != null ? InstallStep.waiting : InstallStep.copying);
    });
    _installer
        .install(source: widget.source, target: _target, desktopShortcut: _desktop, waitPid: widget.args.waitPid)
        .listen(
          (p) {
            if (mounted) setState(() => _progress = p);
          },
          onError: (Object e) {
            if (mounted) {
              setState(() {
                _stage = _Stage.failed;
                _error = e is InstallError ? e.message : 'Váratlan hiba: $e';
              });
            }
          },
          onDone: () async {
            if (!mounted || _stage == _Stage.failed) return;
            setState(() => _stage = _Stage.done);
            if (_kind == SetupKind.update) {
              // Frissítés után kérdés nélkül indul az új Vela.
              await Future<void>.delayed(const Duration(milliseconds: 700));
              await _finish(launch: true);
            }
          },
        );
  }

  Future<void> _finish({required bool launch}) async {
    if (launch) {
      try {
        await widget.system.launch('$_target${Platform.pathSeparator}vela.exe');
      } on Object {
        // Ha nem indul, a Start menüből elindítható.
      }
    }
    widget.exitApp(0);
  }

  Future<void> _uninstall() async {
    setState(() => _stage = _Stage.running);
    try {
      final data = [
        for (final v in ['APPDATA', 'LOCALAPPDATA'])
          if (Platform.environment[v] case final String base when base.isNotEmpty) '$base${Platform.pathSeparator}Vela',
      ];
      await _installer.uninstall(installDir: _target, removeData: _removeData, dataDirs: data);
      if (mounted) setState(() => _stage = _Stage.removed);
    } on Object catch (e) {
      if (mounted) {
        setState(() {
          _stage = _Stage.failed;
          _error = 'Az eltávolítás nem sikerült: $e';
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Scaffold(
      backgroundColor: const Color(0xFF08080A),
      body: Stack(fit: StackFit.expand, children: [
        const LoginBackground(),
        Row(children: [
          const SizedBox(width: 290, child: _Hero()),
          Expanded(
            child: Padding(
              padding: const EdgeInsets.fromLTRB(VelaSpace.s8, VelaSpace.s8, VelaSpace.s8, VelaSpace.s6),
              child: AnimatedSwitcher(
                duration: VelaMotion.slow,
                child: KeyedSubtree(key: ValueKey(_stage), child: _content(c)),
              ),
            ),
          ),
        ]),
      ]),
    );
  }

  Widget _content(VelaColorScheme c) => switch (_stage) {
        _Stage.loading => const SizedBox(),
        _Stage.welcome => _welcome(c),
        _Stage.running => _running(c),
        _Stage.done => _done(c),
        _Stage.failed => _failed(c),
        _Stage.uninstall => _confirmUninstall(c),
        _Stage.removed => _removed(c),
      };

  Widget _welcome(VelaColorScheme c) {
    final installed = _installed;
    final (label, title, action) = switch (installed) {
      null => ('TELEPÍTÉS', 'Vela $velaVersion', 'Telepítés'),
      final v when v == velaVersion => ('ÚJRATELEPÍTÉS', 'Vela $velaVersion', 'Újratelepítés'),
      final v => ('FRISSÍTÉS', '$v → $velaVersion', 'Frissítés'),
    };
    return _Page(
      label: label,
      title: title,
      text: installed == null
          ? 'Bit-perfect zenelejátszó a saját szerveredhez. A felhasználói mappádba kerül, rendszergazdai jog nem kell hozzá.'
          : 'Ezen a gépen már van Vela. A beállításaid és a bejelentkezésed megmaradnak.',
      body: [
        Text('HELY', style: VelaTypography.labelCaps.copyWith(color: c.textMuted)),
        const SizedBox(height: VelaSpace.s2),
        GlassPanel(
          padding: const EdgeInsets.fromLTRB(VelaSpace.s4, VelaSpace.s2, VelaSpace.s2, VelaSpace.s2),
          child: Row(children: [
            VelaSvgIcon(VelaIcons.folder, size: 16, color: c.textSecondary),
            const SizedBox(width: VelaSpace.s3),
            Expanded(
              child: Tooltip(
                message: _target,
                child: Text(_target, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.mono.copyWith(fontSize: 12.5, color: c.textPrimary)),
              ),
            ),
            TextButton(onPressed: _choose, child: Text('Módosítás', style: VelaTypography.bodySm.copyWith(color: c.brandAmber, fontWeight: FontWeight.w600))),
          ]),
        ),
        const SizedBox(height: VelaSpace.s4),
        VelaToggle(on: _desktop, label: 'Parancsikon az asztalon', onChanged: (v) => setState(() => _desktop = v)),
      ],
      actions: [
        WideButton(label: 'Mégse', primary: false, onPressed: () => widget.exitApp(0)),
        WideButton(label: action, icon: VelaIcons.check, onPressed: _run),
      ],
    );
  }

  Widget _running(VelaColorScheme c) {
    final p = _progress;
    final update = _kind == SetupKind.update;
    final (title, step) = switch (_kind) {
      SetupKind.uninstall => ('A Vela eltávolítása', 'Parancsikonok és fájlok törlése…'),
      _ => (
          update ? 'Frissítés: Vela $velaVersion' : 'A Vela telepítése',
          switch (p.step) {
            InstallStep.waiting => 'Várakozás, amíg a Vela bezárul…',
            InstallStep.copying => 'Fájlok másolása',
            InstallStep.finishing => 'Az új változat a helyére kerül',
            InstallStep.shortcuts => 'Parancsikonok és a Windows-bejegyzés',
            InstallStep.done => 'Kész',
          },
        ),
    };
    final indeterminate = p.step == InstallStep.waiting || _kind == SetupKind.uninstall;
    return _Page(
      label: update ? 'FRISSÍTÉS' : (_kind == SetupKind.uninstall ? 'ELTÁVOLÍTÁS' : 'TELEPÍTÉS'),
      title: title,
      text: step,
      body: [
        if (indeterminate)
          Row(children: [LoadingArc(size: 22, color: c.brandAmber), const SizedBox(width: VelaSpace.s3), Text('Egy pillanat…', style: VelaTypography.bodySm.copyWith(color: c.textSecondary))])
        else ...[
          TransitionProgressBar(value: p.fraction, height: 6),
          const SizedBox(height: VelaSpace.s2),
          Row(children: [
            Expanded(
              child: Text(p.file ?? '', maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.mono.copyWith(fontSize: 11.5, color: c.textMuted)),
            ),
            const SizedBox(width: VelaSpace.s3),
            Text('${(p.fraction * 100).round()}%', style: VelaTypography.mono.copyWith(fontSize: 12, color: c.textSecondary)),
          ]),
        ],
      ],
      actions: const [],
    );
  }

  Widget _done(VelaColorScheme c) {
    final update = _kind == SetupKind.update;
    return _Page(
      label: 'KÉSZ',
      title: update ? 'Frissítve: $velaVersion' : 'A Vela telepítve',
      text: update ? 'Indul az új Vela…' : 'A Start menüben is megtalálod. Jó zenélést!',
      icon: _Badge(color: c.statusSuccess, icon: VelaIcons.check),
      body: [
        if (!update) VelaToggle(on: _launch, label: 'A Vela indítása most', onChanged: (v) => setState(() => _launch = v)),
      ],
      actions: [
        if (!update) WideButton(label: 'Befejezés', onPressed: () => _finish(launch: _launch)),
      ],
    );
  }

  Widget _failed(VelaColorScheme c) => _Page(
        label: 'HIBA',
        title: 'Nem sikerült',
        text: _error ?? '',
        icon: _Badge(color: c.statusDanger, icon: VelaIcons.warning),
        body: const [],
        actions: [
          WideButton(label: 'Bezárás', primary: false, onPressed: () => widget.exitApp(1)),
          WideButton(label: 'Újra', icon: VelaIcons.refresh, onPressed: _kind == SetupKind.uninstall ? _uninstall : _run),
        ],
      );

  Widget _confirmUninstall(VelaColorScheme c) => _Page(
        label: 'ELTÁVOLÍTÁS',
        title: 'A Vela eltávolítása',
        text: 'Az app minden fájlja törlődik erről a gépről. A zenéid és a lejátszási listáid a szerveren maradnak.',
        body: [
          VelaToggle(on: _removeData, label: 'A beállítások, a bejelentkezés és a gyorsítótár törlése is', onChanged: (v) => setState(() => _removeData = v)),
        ],
        actions: [
          WideButton(label: 'Mégse', primary: false, onPressed: () => widget.exitApp(0)),
          WideButton(label: 'Eltávolítás', icon: VelaIcons.trash, onPressed: _uninstall),
        ],
      );

  Widget _removed(VelaColorScheme c) => _Page(
        label: 'KÉSZ',
        title: 'A Vela eltávolítva',
        text: _removeData ? 'A beállítások is törlődtek. Köszönjük, hogy kipróbáltad!' : 'A beállításaid megmaradtak, ha később újra telepítenéd.',
        icon: _Badge(color: c.statusSuccess, icon: VelaIcons.check),
        body: const [],
        actions: [WideButton(label: 'Bezárás', onPressed: () => widget.exitApp(0))],
      );
}

/// Egy lépés elrendezése: felirat, cím, szöveg, tartalom, lent a gombok.
class _Page extends StatelessWidget {
  const _Page({required this.label, required this.title, required this.text, required this.body, required this.actions, this.icon});
  final String label;
  final String title;
  final String text;
  final List<Widget> body;
  final List<Widget> actions;
  final Widget? icon;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      if (icon != null) ...[Align(alignment: Alignment.centerLeft, child: icon), const SizedBox(height: VelaSpace.s4)],
      Text(label, style: VelaTypography.labelCaps.copyWith(color: c.brandAmber)),
      const SizedBox(height: VelaSpace.s2),
      Text(title, style: VelaTypography.display.copyWith(fontSize: 34, color: c.textPrimary, height: 1.1)),
      const SizedBox(height: VelaSpace.s3),
      Text(text, style: VelaTypography.body.copyWith(color: c.textSecondary, height: 1.45)),
      const SizedBox(height: VelaSpace.s6),
      ...body,
      const Spacer(),
      Row(mainAxisAlignment: MainAxisAlignment.end, children: [
        for (final (i, a) in actions.indexed) ...[if (i > 0) const SizedBox(width: VelaSpace.s3), SizedBox(width: 168, child: a)],
      ]),
    ]);
  }
}

class _Badge extends StatelessWidget {
  const _Badge({required this.color, required this.icon});
  final Color color;
  final VelaIcons icon;

  @override
  Widget build(BuildContext context) => Container(
        width: 48,
        height: 48,
        decoration: BoxDecoration(shape: BoxShape.circle, color: color.withValues(alpha: 0.16), border: Border.all(color: color.withValues(alpha: 0.5))),
        alignment: Alignment.center,
        child: VelaSvgIcon(icon, size: 22, color: color),
      );
}

/// A bal oldal: lélegző csempék (mint az indítóképernyőn), előttük a Vela jele.
class _Hero extends StatefulWidget {
  const _Hero();

  @override
  State<_Hero> createState() => _HeroState();
}

class _HeroState extends State<_Hero> with SingleTickerProviderStateMixin {
  late final _c = AnimationController(vsync: this, duration: const Duration(milliseconds: 2400));

  @override
  void initState() {
    super.initState();
    if (!WidgetsBinding.instance.platformDispatcher.accessibilityFeatures.disableAnimations) _c.repeat();
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  double _glow(int i) {
    final phase = ((i * 7) % 13) / 13;
    final t = (_c.value - phase) % 1.0;
    return t < 0.25 ? (t < 0.1 ? t / 0.1 : 1 - (t - 0.1) / 0.15) : 0;
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return ClipRect(
      child: Stack(fit: StackFit.expand, children: [
        LayoutBuilder(builder: (context, box) {
          const tile = 112.0;
          final cols = (box.maxWidth / tile).ceil() + 1;
          final rows = (box.maxHeight / tile).ceil() + 1;
          return AnimatedBuilder(
            animation: _c,
            builder: (context, _) => Stack(children: [
              for (var r = 0; r < rows; r++)
                for (var col = 0; col < cols; col++)
                  Positioned(
                    left: col * tile - tile / 3,
                    top: r * tile - tile / 4,
                    width: tile - 8,
                    height: tile - 8,
                    child: Opacity(
                      opacity: (0.14 + 0.45 * _glow(r * cols + col)).clamp(0.0, 1.0),
                      child: DecoratedBox(
                        decoration: BoxDecoration(
                          borderRadius: BorderRadius.circular(VelaRadius.card),
                          gradient: LinearGradient(
                            begin: Alignment.topLeft,
                            end: Alignment.bottomRight,
                            colors: [
                              Color.lerp(const Color(0xFF1B1C22), const Color(0xFF6B3E12), ((r + col) % 5) / 5)!,
                              const Color(0xFF15161B),
                            ],
                          ),
                        ),
                      ),
                    ),
                  ),
            ]),
          );
        }),
        const DecoratedBox(
          decoration: BoxDecoration(
            gradient: LinearGradient(colors: [Color(0x6608080A), Color(0xCC08080A), Color(0xFF08080A)], stops: [0, 0.75, 1]),
          ),
        ),
        Center(
          child: Column(mainAxisSize: MainAxisSize.min, children: [
            const VelaMark(height: 58),
            const SizedBox(height: VelaSpace.s3),
            VelaWordmark(height: 26, color: c.textPrimary),
            const SizedBox(height: VelaSpace.s2),
            Text(velaVersion, style: VelaTypography.mono.copyWith(fontSize: 12, color: c.textMuted)),
          ]),
        ),
      ]),
    );
  }
}
