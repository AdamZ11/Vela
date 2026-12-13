/// A telepítő képernyői (a Vela maga rajzolja őket) a választott „A – Hi-fi doboz” irány
/// szerint (design/tervek/telepito-valasztas.md): balra képi panel a vitorla vízjelével, a
/// hangulatot követő színnel; jobbra tárgyszerű tartalom pontos adatokkal.
///
/// Telepítés, frissítés (`--frissites`, kérdés nélkül) és eltávolítás (`--eltavolitas`).
library;

import 'dart:async';
import 'dart:io';
import 'dart:math' as math;

import 'package:file_selector/file_selector.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_ui/vela_ui.dart';

import '../update/update.dart' show Version;
import '../version.dart';
import 'installer.dart';

/// Kilépés (tesztben felülírható).
typedef ExitApp = void Function(int code);

class SetupApp extends StatelessWidget {
  const SetupApp({super.key, required this.args, required this.system, required this.source, this.exitApp = exit, this.installer, this.dataDirs});

  final SetupArgs args;
  final SystemIntegration system;

  /// A kibontott app mappája (telepítéskor ezt másoljuk).
  final String source;
  final ExitApp exitApp;
  final Installer? installer;

  /// A beállítások és a gyorsítótár mappája (tesztben felülírható).
  final ({String settings, String cache})? dataDirs;

  @override
  Widget build(BuildContext context) => MaterialApp(
        title: 'Vela telepítő',
        debugShowCheckedModeBanner: false,
        theme: VelaTheme.dark(),
        home: SetupPage(args: args, system: system, source: source, exitApp: exitApp, installer: installer, dataDirs: dataDirs),
      );
}

enum _Screen { loading, welcome, custom, running, done, busy, failed, uninstall, removed }

/// A bal panel hangulata: meleg (telepítés), hideg (kész), halvány (hiba, eltávolítás).
enum _Mood { warm, cold, dim }

class SetupPage extends StatefulWidget {
  const SetupPage({super.key, required this.args, required this.system, required this.source, required this.exitApp, this.installer, this.dataDirs});

  final SetupArgs args;
  final SystemIntegration system;
  final String source;
  final ExitApp exitApp;
  final Installer? installer;
  final ({String settings, String cache})? dataDirs;

  @override
  State<SetupPage> createState() => _SetupPageState();
}

class _SetupPageState extends State<SetupPage> {
  late final Installer _installer = widget.installer ?? Installer(widget.system, withoutSystem: widget.args.withoutSystem);
  var _screen = _Screen.loading;
  String _target = '';
  String? _installed;
  var _desktop = false;
  var _startMenu = true;
  var _size = 0;
  int? _free;
  InstallProgress _progress = const InstallProgress(InstallStep.copying);
  var _cancel = false;
  String? _error;
  String _errorCode = '';

  // A „Vela most fut” képernyő.
  List<int> _busy = const [];
  VoidCallback _afterBusy = () {};
  var _closing = false;
  var _closeFailed = false;

  // A „Kész” képernyő kártyái.
  List<SetupServer>? _servers;
  SetupOutput? _output;

  // Eltávolítás.
  var _keepSettings = true;
  var _clearCache = true;
  var _cacheSize = 0;
  var _settingsSize = 0;

  SetupKind get _kind => widget.args.kind;
  bool get _update => _kind == SetupKind.update;

  ({String settings, String cache}) get _data =>
      widget.dataDirs ??
      (
        settings: '${Platform.environment['APPDATA'] ?? ''}${Platform.pathSeparator}Vela',
        cache: '${Platform.environment['LOCALAPPDATA'] ?? ''}${Platform.pathSeparator}Vela',
      );

  @override
  void initState() {
    super.initState();
    unawaited(_prepare());
  }

  Future<void> _prepare() async {
    switch (_kind) {
      case SetupKind.uninstall:
        _target = widget.args.target ?? File(Platform.resolvedExecutable).parent.path;
        if (InstallInfo.read(Directory(_target)) == null) {
          if (mounted) _fail(notInstalled(_target));
          return;
        }
        _size = Installer.folderSize(_target);
        _settingsSize = Installer.folderSize(_data.settings);
        _cacheSize = Installer.folderSize(_data.cache);
        if (mounted) setState(() => _screen = _Screen.uninstall);
      case SetupKind.update:
        _target = widget.args.target ?? await _installer.defaultTarget();
        final info = InstallInfo.read(Directory(_target));
        _installed = info?.version;
        _desktop = info?.desktopShortcut ?? false;
        _size = Installer.folderSize(widget.source);
        _run();
      case SetupKind.install:
        try {
          _target = widget.args.target ?? await _installer.defaultTarget();
        } on Object {
          _target = '${Platform.environment['LOCALAPPDATA'] ?? r'C:\'}${Platform.pathSeparator}Programs${Platform.pathSeparator}Vela';
        }
        _readTarget();
        _size = Installer.folderSize(widget.source);
        if (mounted) setState(() => _screen = _Screen.welcome);
    }
  }

  /// A célmappa adatai: telepített verzió, asztali ikon, szabad hely.
  void _readTarget() {
    final info = InstallInfo.read(Directory(_target));
    _installed = info?.version;
    if (info != null) _desktop = info.desktopShortcut;
    try {
      _free = widget.system.freeSpace(_target);
    } on Object {
      _free = null;
    }
  }

  Future<void> _browse() async {
    final dir = await getDirectoryPath(initialDirectory: Directory(_target).parent.path, confirmButtonText: 'Ide telepítsd');
    if (dir == null || !mounted) return;
    setState(() {
      _target = Installer.normalizeTarget(dir);
      _readTarget();
    });
  }

  bool get _enoughSpace => _free == null || _free! > _size + (_size ~/ 10);

  /// Telepítés előtt: ha a célmappából fut a Vela, előbb be kell zárni.
  void _start() {
    final busy = widget.system.processesIn(_target);
    if (busy.isNotEmpty) {
      setState(() {
        _busy = busy;
        _afterBusy = _run;
        _closeFailed = false;
        _screen = _Screen.busy;
      });
      return;
    }
    _run();
  }

  void _run() {
    _cancel = false;
    setState(() {
      _screen = _Screen.running;
      _error = null;
      _progress = InstallProgress(_update && widget.args.waitPid != null ? InstallStep.waiting : InstallStep.copying);
    });
    if (!_update) unawaited(_probe());
    _installer
        .install(
          source: widget.source,
          target: _target,
          desktopShortcut: _desktop,
          startMenu: _startMenu,
          waitPid: widget.args.waitPid,
          cancelled: () => _cancel,
        )
        .listen(
          (p) {
            if (mounted) setState(() => _progress = p);
          },
          onError: (Object e) {
            if (!mounted) return;
            if (e is InstallCancelled) {
              setState(() => _screen = _Screen.welcome);
              return;
            }
            _fail(e);
          },
          onDone: () async {
            if (!mounted || _screen != _Screen.running) return;
            setState(() => _screen = _Screen.done);
            if (_update) {
              // Frissítés után kérdés nélkül indul az új Vela.
              await Future<void>.delayed(const Duration(milliseconds: 900));
              await _finish(launch: true);
            }
          },
        );
  }

  void _fail(Object e) {
    final (message, code) = switch (e) {
      InstallError(:final message, :final code) => (message, code),
      FileSystemException(:final message, :final path) => ('A fájlok nem írhatók${path == null ? '' : ' ($path)'}: $message.', 'VELA-E-IRAS'),
      _ => ('Váratlan hiba: $e', 'VELA-E-HIBA'),
    };
    setState(() {
      _screen = _Screen.failed;
      _error = message;
      _errorCode = code;
    });
  }

  /// A „Kész” képernyő adatai: szerver a hálózaton, alapértelmezett kimenet.
  Future<void> _probe() async {
    final (servers, output) = await (widget.system.findServers(), widget.system.defaultOutput()).wait;
    if (mounted) {
      setState(() {
        _servers = servers;
        _output = output;
      });
    }
  }

  Future<void> _closeAndContinue() async {
    setState(() {
      _closing = true;
      _closeFailed = false;
    });
    for (final pid in _busy) {
      await widget.system.closeProcess(pid);
    }
    if (!mounted) return;
    final still = widget.system.processesIn(_target);
    setState(() {
      _closing = false;
      _busy = still;
      _closeFailed = still.isNotEmpty;
    });
    if (still.isEmpty) _afterBusy();
  }

  void _recheck() {
    final still = widget.system.processesIn(_target);
    if (still.isEmpty) {
      _afterBusy();
    } else {
      setState(() => _busy = still);
    }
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

  void _askUninstall() {
    final busy = widget.system.processesIn(_target);
    if (busy.isNotEmpty) {
      setState(() {
        _busy = busy;
        _afterBusy = _uninstall;
        _closeFailed = false;
        _screen = _Screen.busy;
      });
      return;
    }
    _uninstall();
  }

  Future<void> _uninstall() async {
    setState(() => _screen = _Screen.running);
    try {
      await _installer.uninstall(installDir: _target, removeDirs: [if (!_keepSettings) _data.settings, if (_clearCache) _data.cache]);
      if (mounted) setState(() => _screen = _Screen.removed);
    } on InstallError catch (e) {
      if (mounted) _fail(e);
    } on Object catch (e) {
      if (mounted) _fail(InstallError('Az eltávolítás nem sikerült: $e', code: 'VELA-E-ELTAVOLITAS'));
    }
  }

  _Mood get _mood => switch (_screen) {
        _Screen.done => _Mood.cold,
        _Screen.busy || _Screen.failed || _Screen.uninstall || _Screen.removed => _Mood.dim,
        _Screen.running when _kind == SetupKind.uninstall => _Mood.dim,
        _ => _Mood.warm,
      };

  @override
  Widget build(BuildContext context) {
    final still = MediaQuery.disableAnimationsOf(context);
    return Scaffold(
      backgroundColor: const Color(0xFF0D0D10),
      body: TweenAnimationBuilder<double>(
        // Nyitás (N1): az ablak tartalma 0,98-ról nő fel és előtűnik.
        tween: Tween(begin: still ? 1 : 0, end: 1),
        duration: const Duration(milliseconds: 200),
        curve: Curves.easeOutCubic,
        builder: (context, t, child) => Opacity(opacity: t, child: Transform.scale(scale: 0.98 + 0.02 * t, child: child)),
        child: Row(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          SizedBox(width: 300, child: _Hero(mood: _mood, child: KeyedSubtree(key: ValueKey(_sideKey), child: _side()))),
          Expanded(
            child: _Slide(
              child: KeyedSubtree(
                key: ValueKey(_screen),
                child: Padding(padding: const EdgeInsets.fromLTRB(28, 24, 28, 22), child: _content()),
              ),
            ),
          ),
        ]),
      ),
    );
  }

  String get _sideKey => switch (_screen) {
        _Screen.running when _kind == SetupKind.uninstall => 'kept',
        _Screen.running when _update => 'update',
        _Screen.running => 'features',
        _Screen.uninstall || _Screen.removed => 'kept',
        _ => 'slogan',
      };

  Widget _side() => switch (_sideKey) {
        'features' => const _Features(),
        'update' => _UpdateSide(from: _installed, to: velaVersion),
        'kept' => const _KeptNote(),
        _ => const _Slogan(),
      };

  Widget _content() => switch (_screen) {
        _Screen.loading => const SizedBox(),
        _Screen.welcome => _welcome(),
        _Screen.custom => _custom(),
        _Screen.running => _kind == SetupKind.uninstall ? _removing() : _running(),
        _Screen.done => _done(),
        _Screen.busy => _busyScreen(),
        _Screen.failed => _failed(),
        _Screen.uninstall => _confirmUninstall(),
        _Screen.removed => _removed(),
      };

  (String title, String action) get _welcomeLabels {
    final installed = _installed;
    if (installed == null) return ('Vela telepítése', 'Telepítés');
    if (installed == velaVersion) return ('Vela újratelepítése', 'Újratelepítés');
    final older = switch ((Version.parse(installed), Version.parse(velaVersion))) {
      (final a?, final b?) => b > a,
      _ => true,
    };
    return older ? ('Vela frissítése', 'Frissítés') : ('Vela visszaállítása', 'Visszaállítás');
  }

  Widget _welcome() {
    final c = context.vela;
    final (title, action) = _welcomeLabels;
    return _Layout(
      body: [
        _H1(title),
        _Sub(_installed == null
            ? 'Bit-perfect lejátszás, Automix és Connect a saját zenetáradhoz.'
            : 'Ezen a gépen már van Vela. A bejelentkezésed és a beállításaid megmaradnak.'),
        const SizedBox(height: 14),
        _Kv([
          ('Hely', _target),
          if (_installed case final v?) ('Telepített verzió', v == velaVersion ? v : '$v → $velaVersion'),
          ('Szükséges hely', formatSize(_size)),
          ('Rendszergazda', 'nem kell'),
        ]),
        const SizedBox(height: 10),
        Text.rich(
          TextSpan(children: [
            const TextSpan(text: 'Csak ehhez a Windows-fiókhoz telepít. '),
            WidgetSpan(
              alignment: PlaceholderAlignment.baseline,
              baseline: TextBaseline.alphabetic,
              child: _Link('Licencek', onTap: () => showLicensePage(context: context, applicationName: 'Vela', applicationVersion: velaVersion)),
            ),
          ]),
          style: VelaTypography.meta.copyWith(fontSize: 11.5, color: c.textMuted),
        ),
        if (!_enoughSpace) _Warn('Nincs elég hely ezen a meghajtón (szabad: ${formatSize(_free!)}).'),
      ],
      left: [_Btn('Beállítások', onPressed: () => setState(() => _screen = _Screen.custom))],
      right: [
        _Btn('Mégse', onPressed: () => widget.exitApp(0)),
        _Btn(action, kind: _BtnKind.primary, onPressed: _enoughSpace ? _start : null),
      ],
    );
  }

  Widget _custom() {
    final c = context.vela;
    return _Layout(
      body: [
        const _H1('Beállítások'),
        const SizedBox(height: 14),
        Text('Telepítés helye', style: VelaTypography.meta.copyWith(color: c.textSecondary)),
        const SizedBox(height: 6),
        Row(children: [
          Expanded(
            child: Container(
              height: 34,
              padding: const EdgeInsets.symmetric(horizontal: 10),
              alignment: Alignment.centerLeft,
              decoration: BoxDecoration(
                color: const Color(0x05FFFFFF),
                border: Border.all(color: c.borderStrong),
                borderRadius: BorderRadius.circular(VelaRadius.control),
              ),
              child: Tooltip(
                message: _target,
                child: Text(_target, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.mono.copyWith(color: c.textPrimary)),
              ),
            ),
          ),
          const SizedBox(width: 8),
          _Btn('Tallózás', onPressed: _browse),
        ]),
        if (_installed case final v?) ...[const SizedBox(height: 6), _Fine('Itt már van Vela ($v): a helyére kerül, a beállításai megmaradnak.')],
        const SizedBox(height: 14),
        Text('PARANCSIKONOK', style: VelaTypography.labelCaps.copyWith(fontSize: 10.5, letterSpacing: 1.4, color: c.textMuted)),
        const SizedBox(height: 2),
        _Check('Start menü', on: _startMenu, onChanged: (v) => setState(() => _startMenu = v)),
        _Check('Asztali parancsikon', on: _desktop, onChanged: (v) => setState(() => _desktop = v)),
        if (!_enoughSpace) _Warn('Nincs elég hely ezen a meghajtón.'),
      ],
      left: [
        Text(
          'Szükséges ${formatSize(_size)}\n${_free == null ? '' : 'szabad ${formatSize(_free!)}'}',
          style: VelaTypography.mono.copyWith(fontSize: 11, color: c.textMuted, height: 1.4),
        ),
      ],
      right: [
        _Btn('Vissza', onPressed: () => setState(() => _screen = _Screen.welcome)),
        _Btn(_welcomeLabels.$2, kind: _BtnKind.primary, onPressed: _enoughSpace ? _start : null),
      ],
    );
  }

  List<(InstallStep, String)> get _steps => [
        if (_update && widget.args.waitPid != null) (InstallStep.waiting, 'A Vela bezárására vár'),
        (InstallStep.copying, 'Fájlok másolása'),
        (InstallStep.finishing, 'Az új változat a helyére kerül'),
        if (!widget.args.withoutSystem) ...[
          (InstallStep.shortcuts, 'Start menü, parancsikonok'),
          (InstallStep.registering, 'Bejegyzés a Telepített alkalmazások közé'),
        ],
      ];

  double get _fraction => switch (_progress.step) {
        InstallStep.waiting => 0,
        InstallStep.copying => 0.9 * _progress.fraction,
        InstallStep.finishing => 0.94,
        InstallStep.shortcuts => 0.97,
        InstallStep.registering => 0.99,
        InstallStep.done => 1,
      };

  Widget _running() {
    final c = context.vela;
    final p = _progress;
    final steps = _steps;
    final current = steps.where((s) => s.$1 == p.step).firstOrNull?.$2 ?? 'Kész';
    return _Layout(
      body: [
        Row(crossAxisAlignment: CrossAxisAlignment.end, children: [
          Expanded(child: _H1(_update ? 'Frissítés' : 'Telepítés')),
          Text('${(_fraction * 100).floor()}%', style: VelaTypography.mono.copyWith(fontSize: 28, letterSpacing: -1, color: c.textPrimary, height: 1)),
        ]),
        const SizedBox(height: 14),
        _Waveform(progress: _fraction),
        const SizedBox(height: 12),
        Text(current, style: VelaTypography.bodySm.copyWith(color: c.textPrimary)),
        const SizedBox(height: 2),
        Text(
          p.file == null ? ' ' : '…${Platform.pathSeparator}Vela${Platform.pathSeparator}${p.file}',
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: VelaTypography.mono.copyWith(fontSize: 11, color: c.textMuted),
        ),
        const SizedBox(height: 14),
        for (final (step, label) in steps)
          Padding(
            padding: const EdgeInsets.only(bottom: 7),
            child: _StepRow(
              label: label,
              state: p.step == InstallStep.done || step.index < p.step.index
                  ? _StepState.done
                  : step == p.step
                      ? _StepState.active
                      : _StepState.pending,
            ),
          ),
      ],
      right: [
        if (!_update) _Btn('Mégse', onPressed: p.step == InstallStep.copying && !_cancel ? () => setState(() => _cancel = true) : null),
      ],
    );
  }

  Widget _removing() {
    final c = context.vela;
    return _Layout(body: [
      const _H1('Eltávolítás'),
      const SizedBox(height: 18),
      Row(children: [
        LoadingArc(size: 18, color: c.brandAmber),
        const SizedBox(width: 10),
        Text('Parancsikonok, bejegyzés és fájlok törlése…', style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
      ]),
    ]);
  }

  Widget _done() {
    if (_update) {
      return const _Layout(body: [
        _DoneHeader(title: 'Frissítve: $velaVersion', text: 'Indul az új Vela…'),
      ]);
    }
    final servers = _servers;
    final cards = <Widget>[
      if (servers == null)
        const _Card(icon: _CardIcon.searching, title: 'Szerver keresése…', detail: 'a helyi hálózaton')
      else if (servers.isEmpty)
        const _Card(icon: _CardIcon.server, title: 'Nem találtunk szervert a hálózaton', detail: 'Az első indításkor megadhatod a címét.')
      else
        for (final s in servers.take(2)) _Card(icon: _CardIcon.online, title: s.name, detail: '${s.host}:${s.port} · a hálózaton', trailing: 'elérhető', highlight: true),
      if (_output case final o?)
        _Card(
          icon: _CardIcon.dac,
          title: o.name,
          detail: o.asio ? 'ASIO · natív DSD' : 'WASAPI kizárólagos · alapértelmezett kimenet',
          tag: 'Bit-perfect',
        ),
    ];
    return _Layout(
      body: [
        _DoneHeader(
          title: 'Kész, minden a helyén',
          text: servers == null ? 'Megkeressük a szervert és a kimenetet.' : 'Megkerestük a szervert és a kimenetet.',
        ),
        const SizedBox(height: 6),
        for (final (i, card) in cards.indexed) _Stagger(index: i, child: card),
      ],
      right: [
        _Btn('Bezárás', onPressed: () => _finish(launch: false)),
        _Btn('Vela indítása', kind: _BtnKind.primary, onPressed: () => _finish(launch: true)),
      ],
    );
  }

  Widget _busyScreen() {
    final c = context.vela;
    return _Layout(
      body: [
        Row(children: [
          _Nod(child: VelaSvgIcon(VelaIcons.warning, size: 28, color: c.statusWarning)),
          const SizedBox(width: 12),
          const Expanded(child: _H1('A Vela most fut')),
        ]),
        const SizedBox(height: 10),
        Text(
          _kind == SetupKind.uninstall
              ? 'Az eltávolításhoz be kell zárni. A lejátszás leáll.'
              : 'A telepítéshez be kell zárni. A lejátszás leáll; a bejelentkezésed és a beállításaid megmaradnak.',
          style: VelaTypography.bodySm.copyWith(color: c.textSecondary, height: 1.5),
        ),
        const SizedBox(height: 14),
        _Box(lines: [
          ('vela.exe · ${_busy.length == 1 ? 'folyamat' : 'folyamatok'}: ${_busy.join(', ')}', false),
          ('Kód: VELA-E-FUT · $_target', true),
        ]),
        if (_closeFailed) _Warn('A Vela nem zárult be. Zárd be kézzel, majd próbáld újra.'),
      ],
      left: [_Btn('Mégse', onPressed: () => widget.exitApp(0))],
      right: [
        _Btn('Újrapróbálás', onPressed: _closing ? null : _recheck),
        _Btn('Bezárás és folytatás', kind: _BtnKind.primary, busy: _closing, onPressed: _closing ? null : _closeAndContinue),
      ],
    );
  }

  Widget _failed() {
    final c = context.vela;
    return _Layout(
      body: [
        Row(children: [
          _Nod(child: VelaSvgIcon(VelaIcons.warning, size: 28, color: c.statusDanger)),
          const SizedBox(width: 12),
          const Expanded(child: _H1('Nem sikerült')),
        ]),
        const SizedBox(height: 10),
        Text(_error ?? '', style: VelaTypography.bodySm.copyWith(color: c.textSecondary, height: 1.5)),
        const SizedBox(height: 14),
        _Box(lines: [('Kód: $_errorCode', false), ('Hely: $_target', true)]),
        if (_kind != SetupKind.uninstall) ...[
          const SizedBox(height: 10),
          const _Fine('A korábbi telepítés (ha volt) érintetlen maradt.'),
        ],
      ],
      left: [_Btn('Bezárás', onPressed: () => widget.exitApp(1))],
      right: [
        if (_kind == SetupKind.install) _Btn('Vissza', onPressed: () => setState(() => _screen = _Screen.welcome)),
        // Nem telepített mappánál az újrapróbálás sem segít.
        if (_errorCode != 'VELA-E-NEMTELEPITETT')
          _Btn('Újrapróbálás', kind: _BtnKind.primary, onPressed: _kind == SetupKind.uninstall ? _askUninstall : _start),
      ],
    );
  }

  Widget _confirmUninstall() {
    final c = context.vela;
    final freed = _size + (_clearCache ? _cacheSize : 0) + (_keepSettings ? 0 : _settingsSize);
    return _Layout(
      body: [
        const _H1('Vela eltávolítása'),
        const _Sub('Csak ez a gép érintett, a szerveren minden marad.'),
        const SizedBox(height: 12),
        _Check('Beállítások megtartása', detail: '(bejelentkezés, kimenet, Automix)', on: _keepSettings, onChanged: (v) => setState(() => _keepSettings = v)),
        _Check(
          'A borítók gyorsítótárának törlése',
          on: _clearCache,
          onChanged: (v) => setState(() => _clearCache = v),
          trailing: Text(formatSize(_cacheSize), style: VelaTypography.mono.copyWith(color: c.textSecondary)),
        ),
        const SizedBox(height: 4),
        _Kv([('Felszabaduló hely', formatSize(freed)), ('Hely', _target)]),
      ],
      right: [
        _Btn('Mégse', onPressed: () => widget.exitApp(0)),
        _Btn('Eltávolítás', kind: _BtnKind.danger, onPressed: _askUninstall),
      ],
    );
  }

  Widget _removed() => _Layout(
        body: [
          _DoneHeader(
            title: 'A Vela eltávolítva',
            text: _keepSettings ? 'A beállításaid megmaradtak, ha később újra telepítenéd.' : 'A beállítások is törlődtek. Köszönjük, hogy kipróbáltad!',
          ),
        ],
        right: [_Btn('Bezárás', kind: _BtnKind.primary, onPressed: () => widget.exitApp(0))],
      );
}

/// A spektrum színe a 0–1 helyen (borostyán → korall → rózsaszín → ibolya).
Color _spectrum(double t) {
  const stops = [0.0, 0.35, 0.7, 1.0];
  const colors = [Color(0xFFF0C46A), Color(0xFFF5906B), Color(0xFFEC6F9B), Color(0xFFA78BFA)];
  for (var i = 1; i < stops.length; i++) {
    if (t <= stops[i]) return Color.lerp(colors[i - 1], colors[i], (t - stops[i - 1]) / (stops[i] - stops[i - 1]))!;
  }
  return colors.last;
}

const _spectrumGradient = LinearGradient(colors: [Color(0xFFF0C46A), Color(0xFFF5906B), Color(0xFFEC6F9B), Color(0xFFA78BFA)], stops: [0, 0.35, 0.7, 1]);

// ================= Elrendezés és építőkockák =================

/// Egy képernyő: fent a tartalom, lent a gombsor (balra és jobbra igazított gombok).
class _Layout extends StatelessWidget {
  const _Layout({required this.body, this.left = const [], this.right = const []});
  final List<Widget> body;
  final List<Widget> left;
  final List<Widget> right;

  @override
  Widget build(BuildContext context) => Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Expanded(
          child: SingleChildScrollView(
            physics: const ClampingScrollPhysics(),
            child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: body),
          ),
        ),
        if (left.isNotEmpty || right.isNotEmpty)
          Padding(
            padding: const EdgeInsets.only(top: 12),
            child: Row(crossAxisAlignment: CrossAxisAlignment.end, children: [
              for (final (i, w) in left.indexed) ...[if (i > 0) const SizedBox(width: 8), w],
              const SizedBox(width: 8),
              // Ha nagy a betűméret, és nem férnek el egymás mellett, egymás alá kerülnek.
              Expanded(
                child: Align(
                  alignment: Alignment.bottomRight,
                  child: OverflowBar(
                    spacing: 8,
                    overflowSpacing: 8,
                    alignment: MainAxisAlignment.end,
                    overflowAlignment: OverflowBarAlignment.end,
                    children: right,
                  ),
                ),
              ),
            ]),
          ),
      ]);
}

class _H1 extends StatelessWidget {
  const _H1(this.text);
  final String text;

  @override
  Widget build(BuildContext context) => Text(
        text,
        style: VelaTypography.title.copyWith(fontSize: 22, letterSpacing: -0.4, height: 1.2, color: context.vela.textPrimary),
      );
}

class _Sub extends StatelessWidget {
  const _Sub(this.text);
  final String text;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.only(top: 6),
        child: Text(text, style: VelaTypography.bodySm.copyWith(color: context.vela.textSecondary)),
      );
}

class _Fine extends StatelessWidget {
  const _Fine(this.text);
  final String text;

  @override
  Widget build(BuildContext context) => Text(text, style: VelaTypography.meta.copyWith(fontSize: 11.5, color: context.vela.textMuted));
}

class _Warn extends StatelessWidget {
  const _Warn(this.text);
  final String text;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.only(top: 10),
        child: Text(text, style: VelaTypography.meta.copyWith(color: context.vela.statusWarning)),
      );
}

class _Link extends StatefulWidget {
  const _Link(this.text, {required this.onTap});
  final String text;
  final VoidCallback onTap;

  @override
  State<_Link> createState() => _LinkState();
}

class _LinkState extends State<_Link> {
  var _hover = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: Semantics(
        link: true,
        child: GestureDetector(
          onTap: widget.onTap,
          child: Text(
            widget.text,
            style: VelaTypography.meta.copyWith(
              fontSize: 11.5,
              color: _hover ? c.textPrimary : c.brandAmber,
              decoration: TextDecoration.underline,
              decorationColor: c.brandAmber,
            ),
          ),
        ),
      ),
    );
  }
}

/// Kulcs–érték sorok vékony elválasztókkal; az érték monospace.
class _Kv extends StatelessWidget {
  const _Kv(this.rows);
  final List<(String, String)> rows;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final line = BorderSide(color: c.borderDefault);
    return DecoratedBox(
      decoration: BoxDecoration(border: Border(top: line)),
      child: Column(children: [
        for (final (k, v) in rows)
          Container(
            padding: const EdgeInsets.symmetric(vertical: 8),
            decoration: BoxDecoration(border: Border(bottom: line)),
            child: Row(children: [
              Text(k, style: VelaTypography.meta.copyWith(fontSize: 12.5, color: c.textSecondary)),
              const SizedBox(width: 12),
              Expanded(
                child: Tooltip(
                  message: v,
                  waitDuration: const Duration(milliseconds: 600),
                  child: Text(v, textAlign: TextAlign.right, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.mono.copyWith(color: c.textPrimary)),
                ),
              ),
            ]),
          ),
      ]),
    );
  }
}

/// Jelölőnégyzet a minta szerint (16 px, bekapcsolva borostyán).
class _Check extends StatelessWidget {
  const _Check(this.label, {required this.on, required this.onChanged, this.detail, this.trailing});
  final String label;
  final String? detail;
  final bool on;
  final ValueChanged<bool> onChanged;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Semantics(
      checked: on,
      label: label,
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: () => onChanged(!on),
          child: Padding(
            padding: const EdgeInsets.symmetric(vertical: 5),
            child: Row(children: [
              AnimatedContainer(
                duration: VelaMotion.fast,
                width: 16,
                height: 16,
                decoration: BoxDecoration(
                  color: on ? c.brandAmber : const Color(0x00000000),
                  border: Border.all(color: on ? c.brandAmber : const Color(0xFF52525B), width: 1.5),
                  borderRadius: BorderRadius.circular(4),
                ),
                alignment: Alignment.center,
                child: on ? VelaSvgIcon(VelaIcons.check, size: 11, strokeWidth: 3, color: c.actionOnPrimary) : null,
              ),
              const SizedBox(width: 10),
              Flexible(
                child: Text.rich(
                  TextSpan(children: [
                    TextSpan(text: label),
                    if (detail != null) TextSpan(text: ' $detail', style: TextStyle(color: c.textMuted)),
                  ]),
                  style: VelaTypography.bodySm.copyWith(color: c.textPrimary),
                ),
              ),
              if (trailing != null) ...[const Spacer(), trailing!],
            ]),
          ),
        ),
      ),
    );
  }
}

enum _BtnKind { plain, primary, danger }

/// Gomb a minta szerint (34 px magas).
class _Btn extends StatefulWidget {
  const _Btn(this.label, {required this.onPressed, this.kind = _BtnKind.plain, this.busy = false});
  final String label;
  final VoidCallback? onPressed;
  final _BtnKind kind;
  final bool busy;

  @override
  State<_Btn> createState() => _BtnState();
}

class _BtnState extends State<_Btn> {
  var _hover = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final enabled = widget.onPressed != null;
    final (bg, fg, border) = switch (widget.kind) {
      _BtnKind.primary => (c.actionPrimary, c.actionOnPrimary, c.actionPrimary),
      _BtnKind.danger => (c.statusDanger, const Color(0xFF1F0606), c.statusDanger),
      _BtnKind.plain => (_hover && enabled ? const Color(0x14FFFFFF) : const Color(0x00000000), c.textPrimary, c.borderStrong),
    };
    final solid = widget.kind != _BtnKind.plain;
    return Semantics(
      button: true,
      enabled: enabled,
      label: widget.label,
      excludeSemantics: true,
      child: MouseRegion(
        cursor: enabled ? SystemMouseCursors.click : SystemMouseCursors.basic,
        onEnter: (_) => setState(() => _hover = true),
        onExit: (_) => setState(() => _hover = false),
        child: GestureDetector(
          onTap: enabled ? widget.onPressed : null,
          child: AnimatedOpacity(
            duration: VelaMotion.fast,
            opacity: enabled || widget.busy ? 1 : 0.45,
            child: AnimatedContainer(
              duration: VelaMotion.fast,
              height: 34,
              padding: const EdgeInsets.symmetric(horizontal: 15),
              decoration: BoxDecoration(
                color: solid && _hover && enabled ? Color.lerp(bg, const Color(0xFFFFFFFF), 0.12) : bg,
                border: Border.all(color: border),
                borderRadius: BorderRadius.circular(9),
              ),
              alignment: Alignment.center,
              child: Row(mainAxisSize: MainAxisSize.min, children: [
                if (widget.busy) ...[LoadingArc(size: 14, color: fg), const SizedBox(width: 8)],
                Text(
                  widget.label,
                  style: VelaTypography.meta.copyWith(fontSize: 12.5, fontWeight: solid ? FontWeight.w600 : FontWeight.w500, color: fg, height: 1),
                ),
              ]),
            ),
          ),
        ),
      ),
    );
  }
}

class _Box extends StatelessWidget {
  const _Box({required this.lines});

  /// (szöveg, halvány-e)
  final List<(String, bool)> lines;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
      decoration: BoxDecoration(
        color: const Color(0x05FFFFFF),
        border: Border.all(color: c.borderDefault),
        borderRadius: BorderRadius.circular(10),
      ),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        for (final (i, (text, dim)) in lines.indexed) ...[
          if (i > 0) const SizedBox(height: 5),
          Text(text, style: VelaTypography.mono.copyWith(fontSize: 11.5, color: dim ? c.textMuted : c.textPrimary)),
        ],
      ]),
    );
  }
}

enum _StepState { pending, active, done }

class _StepRow extends StatelessWidget {
  const _StepRow({required this.label, required this.state});
  final String label;
  final _StepState state;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final dot = switch (state) {
      _StepState.done => Container(
          width: 16,
          height: 16,
          decoration: BoxDecoration(shape: BoxShape.circle, color: c.statusSuccess),
          alignment: Alignment.center,
          child: VelaSvgIcon(VelaIcons.check, size: 11, strokeWidth: 3, color: c.actionOnPrimary),
        ),
      _StepState.active => LoadingArc(size: 16, color: c.brandAmber, stroke: 1.8),
      _StepState.pending => Container(
          width: 16,
          height: 16,
          decoration: BoxDecoration(shape: BoxShape.circle, border: Border.all(color: const Color(0xFF3F3F46), width: 1.5)),
        ),
    };
    return Row(children: [
      dot,
      const SizedBox(width: 10),
      Expanded(
        child: Text(
          label,
          style: VelaTypography.bodySm.copyWith(
            color: switch (state) {
              _StepState.done => c.textSecondary,
              _StepState.active => c.textPrimary,
              _StepState.pending => c.textMuted,
            },
          ),
        ),
      ),
    ]);
  }
}

/// A haladásjelző (P1): 64 sávos hullámforma, a kész rész spektrumszínű.
class _Waveform extends StatelessWidget {
  const _Waveform({required this.progress});
  final double progress;

  @override
  Widget build(BuildContext context) => Semantics(
        label: 'Haladás',
        value: '${(progress * 100).floor()}%',
        child: SizedBox(height: 52, width: double.infinity, child: CustomPaint(painter: _WavePainter(progress))),
      );
}

class _WavePainter extends CustomPainter {
  _WavePainter(this.progress);
  final double progress;

  static const _bars = 64;
  static final _heights = [for (var i = 0; i < _bars; i++) 0.3 + 0.7 * (math.sin(i * 1.71) * math.cos(i * 0.37 + 1)).abs()];

  @override
  void paint(Canvas canvas, Size size) {
    const gap = 3.0;
    final w = (size.width - gap * (_bars - 1)) / _bars;
    final lit = (progress * _bars).round();
    final paint = Paint();
    for (var i = 0; i < _bars; i++) {
      final h = size.height * _heights[i];
      paint.color = i < lit ? _spectrum(i / (_bars - 1)) : const Color(0xFF2E2E33);
      canvas.drawRRect(
        RRect.fromRectAndRadius(Rect.fromLTWH(i * (w + gap), (size.height - h) / 2, w, h), const Radius.circular(2)),
        paint,
      );
    }
  }

  @override
  bool shouldRepaint(_WavePainter old) => (old.progress * _bars).round() != (progress * _bars).round();
}

/// A „Kész” fejléce (E1): a bit-perfect jel pipája kirajzolódik.
class _DoneHeader extends StatelessWidget {
  const _DoneHeader({required this.title, required this.text});
  final String title;
  final String text;

  @override
  Widget build(BuildContext context) {
    final still = MediaQuery.disableAnimationsOf(context);
    return Row(children: [
      TweenAnimationBuilder<double>(
        tween: Tween(begin: still ? 1 : 0, end: 1),
        duration: const Duration(milliseconds: 520),
        curve: Curves.easeOutCubic,
        builder: (context, t, _) => CustomPaint(size: const Size.square(40), painter: _ChipPainter(check: t)),
      ),
      const SizedBox(width: 12),
      Expanded(
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          _H1(title),
          Padding(
            padding: const EdgeInsets.only(top: 4),
            child: Text(text, style: VelaTypography.bodySm.copyWith(color: context.vela.textSecondary)),
          ),
        ]),
      ),
    ]);
  }
}

/// A bit-perfect jel (chip) a 24-es rácson; a [check] a pipa kirajzolt hányada (null: nincs pipa).
class _ChipPainter extends CustomPainter {
  _ChipPainter({this.check});
  final double? check;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.scale(size.width / 24);
    final stroke = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.8
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final white = Paint.from(stroke)..color = const Color(0xFFF4F4F5);
    canvas.drawRRect(RRect.fromRectAndRadius(const Rect.fromLTWH(5, 5, 14, 14), const Radius.circular(3)), white);
    for (final y in [9.0, 15.0]) {
      canvas.drawLine(Offset(2.5, y), Offset(5, y), white);
      canvas.drawLine(Offset(19, y), Offset(21.5, y), white);
    }
    final t = check;
    if (t == null || t <= 0) return;
    final path = Path()
      ..moveTo(8.5, 12)
      ..lineTo(11, 14.5)
      ..lineTo(15.5, 9.5);
    final metric = path.computeMetrics().first;
    canvas.drawPath(
      metric.extractPath(0, metric.length * t.clamp(0.0, 1.0)),
      Paint.from(stroke)..shader = _spectrumGradient.createShader(const Rect.fromLTWH(8, 9, 8, 6)),
    );
  }

  @override
  bool shouldRepaint(_ChipPainter old) => old.check != check;
}

enum _CardIcon { searching, server, online, dac }

/// Szerver- vagy DAC-kártya a „Kész” képernyőn (K1).
class _Card extends StatelessWidget {
  const _Card({required this.icon, required this.title, required this.detail, this.trailing, this.tag, this.highlight = false});
  final _CardIcon icon;
  final String title;
  final String detail;
  final String? trailing;
  final String? tag;
  final bool highlight;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final lead = switch (icon) {
      _CardIcon.searching => LoadingArc(size: 18, color: c.brandAmber),
      _CardIcon.server => VelaSvgIcon(VelaIcons.server, size: 20, color: c.textMuted),
      _CardIcon.online => Container(
          width: 9,
          height: 9,
          margin: const EdgeInsets.symmetric(horizontal: 5),
          decoration: BoxDecoration(shape: BoxShape.circle, color: c.statusSuccess, boxShadow: [BoxShadow(color: c.statusSuccess.withValues(alpha: 0.5), blurRadius: 8)]),
        ),
      _CardIcon.dac => VelaSvgIcon(VelaIcons.dac, size: 22, color: c.brandViolet),
    };
    return Container(
      margin: const EdgeInsets.only(top: 10),
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
      decoration: BoxDecoration(
        color: highlight ? const Color(0x0AF0C46A) : const Color(0x06FFFFFF),
        border: Border.all(color: highlight ? const Color(0x59F0C46A) : c.borderDefault),
        borderRadius: BorderRadius.circular(12),
      ),
      child: Row(children: [
        SizedBox(width: 22, child: Center(child: lead)),
        const SizedBox(width: 12),
        Expanded(
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(title, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.bodySm.copyWith(fontSize: 13.5, fontWeight: FontWeight.w600, color: c.textPrimary)),
            Text(detail, maxLines: 2, overflow: TextOverflow.ellipsis, style: VelaTypography.mono.copyWith(fontSize: 11, color: c.textSecondary)),
          ]),
        ),
        if (trailing != null) ...[const SizedBox(width: 8), Text(trailing!, style: VelaTypography.meta.copyWith(color: c.statusSuccessText))],
        if (tag != null) ...[const SizedBox(width: 8), FormatTag(tag!, tone: TagTone.success)],
      ]),
    );
  }
}

/// A kártyák lépcsőzve úsznak be.
class _Stagger extends StatelessWidget {
  const _Stagger({required this.index, required this.child});
  final int index;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    if (MediaQuery.disableAnimationsOf(context)) return child;
    return TweenAnimationBuilder<double>(
      tween: Tween(begin: 0, end: 1),
      duration: Duration(milliseconds: 420 + 120 * index),
      curve: Interval((300 + 120 * index) / (420 + 120 * index), 1, curve: Curves.easeOutCubic),
      builder: (context, t, child) => Opacity(opacity: t, child: Transform.translate(offset: Offset(0, 8 * (1 - t)), child: child)),
      child: child,
    );
  }
}

/// Hibánál az ikon egyszer „bólint” (H1): 1 → 1,08 → 1.
class _Nod extends StatelessWidget {
  const _Nod({required this.child});
  final Widget child;

  @override
  Widget build(BuildContext context) {
    if (MediaQuery.disableAnimationsOf(context)) return child;
    return TweenAnimationBuilder<double>(
      tween: Tween(begin: 0, end: 1),
      duration: const Duration(milliseconds: 420),
      builder: (context, t, child) => Transform.scale(scale: 1 + 0.08 * math.sin(t * math.pi), child: child),
      child: child,
    );
  }
}

/// Képernyőváltás (V1): a régi tartalom elhalványul, az új 12 px-ről csúszik a helyére.
class _Slide extends StatelessWidget {
  const _Slide({required this.child});
  final Widget child;

  @override
  Widget build(BuildContext context) => AnimatedSwitcher(
        duration: MediaQuery.disableAnimationsOf(context) ? Duration.zero : VelaMotion.slow,
        switchInCurve: Curves.easeOutCubic,
        switchOutCurve: Curves.easeInCubic,
        layoutBuilder: (current, previous) => Stack(fit: StackFit.expand, children: [...previous, ?current]),
        transitionBuilder: (child, animation) => FadeTransition(
          opacity: animation,
          child: AnimatedBuilder(
            animation: animation,
            builder: (context, child) => Transform.translate(offset: Offset(12 * (1 - animation.value), 0), child: child),
            child: child,
          ),
        ),
        child: child,
      );
}

// ================= A bal panel =================

/// A képi bal panel: hangulatszín, a vitorla vízjele, a logó, alul a [child].
class _Hero extends StatelessWidget {
  const _Hero({required this.mood, required this.child});
  final _Mood mood;
  final Widget child;

  static const _moodDuration = Duration(milliseconds: 600);

  @override
  Widget build(BuildContext context) {
    final still = MediaQuery.disableAnimationsOf(context);
    Widget layer(_Mood m, List<GlowSpot> spots) => AnimatedOpacity(
          duration: still ? Duration.zero : _moodDuration,
          curve: Curves.easeInOut,
          opacity: mood == m ? 1 : 0,
          child: Stack(fit: StackFit.expand, children: spots),
        );
    return DecoratedBox(
      decoration: const BoxDecoration(
        color: Color(0xFF0A0A0C),
        border: Border(right: BorderSide(color: Color(0x12FFFFFF))),
      ),
      child: ClipRect(
        child: Stack(fit: StackFit.expand, children: [
          layer(_Mood.warm, const [
            GlowSpot(center: Alignment(-0.56, -0.56), radius: 0.62, color: Color(0x38F0C46A)),
            GlowSpot(center: Alignment(0.64, 0.76), radius: 0.62, color: Color(0x38A78BFA)),
          ]),
          layer(_Mood.cold, const [GlowSpot(center: Alignment(-0.44, -0.48), radius: 0.8, color: Color(0xC71D4E7A))]),
          layer(_Mood.dim, const [GlowSpot(center: Alignment(-0.44, -0.48), radius: 0.8, color: Color(0x0FFFFFFF))]),
          // A vízjel 1200 ms alatt a helyére úszik (N1).
          Positioned(
            left: 40,
            top: 200,
            child: TweenAnimationBuilder<double>(
              tween: Tween(begin: still ? 1 : 0, end: 1),
              duration: VelaMotion.ambient,
              curve: Curves.easeOutCubic,
              builder: (context, t, child) => Opacity(opacity: 0.09 * t, child: Transform.translate(offset: Offset(-24 * (1 - t), 36 * (1 - t)), child: child)),
              child: const ExcludeSemantics(
                child: ColorFiltered(colorFilter: ColorFilter.mode(Color(0xFFFFFFFF), BlendMode.srcIn), child: VelaMark(height: 360)),
              ),
            ),
          ),
          const Positioned(left: 28, top: 24, child: VelaLogo(height: 24)),
          Positioned(
            left: 28,
            right: 28,
            bottom: 26,
            child: AnimatedSwitcher(
              duration: still ? Duration.zero : VelaMotion.slow,
              layoutBuilder: (current, previous) => Stack(alignment: Alignment.bottomLeft, children: [...previous, ?current]),
              child: child,
            ),
          ),
        ]),
      ),
    );
  }
}

class _Slogan extends StatelessWidget {
  const _Slogan();

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
      Text('A saját zenetárad,\nveszteség nélkül.', style: VelaTypography.title.copyWith(fontSize: 24, letterSpacing: -0.6, height: 1.12, color: c.textPrimary)),
      const SizedBox(height: 12),
      const Wrap(spacing: 6, runSpacing: 6, children: [
        FormatTag('Hi-Res', tone: TagTone.hiRes),
        FormatTag('DSD', tone: TagTone.dsd),
        FormatTag('Bit-perfect', tone: TagTone.success),
      ]),
      const SizedBox(height: 12),
      Text('$velaVersion · Windows 10/11 · x64', style: VelaTypography.mono.copyWith(fontSize: 11, color: const Color(0xFF71717A))),
    ]);
  }
}

class _KeptNote extends StatelessWidget {
  const _KeptNote();

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
      Text('A zenéd a szerveren marad.', style: VelaTypography.title.copyWith(fontSize: 22, letterSpacing: -0.4, height: 1.15, color: c.textPrimary)),
      const SizedBox(height: 8),
      Text(
        'A zenetár, a listák és a kedvencek a szerveren vannak. Innen csak az app és a gyorsítótár tűnik el.',
        style: VelaTypography.meta.copyWith(fontSize: 12.5, height: 1.5, color: c.textSecondary),
      ),
    ]);
  }
}

class _UpdateSide extends StatelessWidget {
  const _UpdateSide({required this.from, required this.to});
  final String? from;
  final String to;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
      Text('ÚJ VERZIÓ', style: VelaTypography.mono.copyWith(fontSize: 11, letterSpacing: 1, color: c.brandAmber)),
      const SizedBox(height: 4),
      Text(to, style: VelaTypography.mono.copyWith(fontSize: 40, letterSpacing: -1.5, height: 1.1, color: c.textPrimary)),
      if (from != null) ...[
        const SizedBox(height: 6),
        Text('korábbi: $from', style: VelaTypography.mono.copyWith(fontSize: 11.5, color: c.textSecondary)),
      ],
    ]);
  }
}

/// Telepítés közben a bal panel a Vela tudását mutatja be (F1), ötmásodpercenként váltva.
class _Features extends StatefulWidget {
  const _Features();

  static const items = [
    ('Automix', 'DJ-szerű átmenetek tempó és hangnem szerint, a saját szervereden kiszámolva.'),
    ('Dalszöveg', 'Szinkronizált dalszöveg a fájlból, .lrc-ből vagy az LRCLIB-ről.'),
    ('Connect', 'A telefonod a távirányító, a gép szól.'),
    ('Bit-perfect', 'WASAPI kizárólagos mód, DSD natívan vagy DoP-pal. A jelút mindig látszik.'),
  ];

  @override
  State<_Features> createState() => _FeaturesState();
}

class _FeaturesState extends State<_Features> {
  var _i = 0;
  late final Timer _timer = Timer.periodic(const Duration(seconds: 5), (_) => setState(() => _i = (_i + 1) % _Features.items.length));

  @override
  void initState() {
    super.initState();
    _timer;
  }

  @override
  void dispose() {
    _timer.cancel();
    super.dispose();
  }

  Widget _icon(int i) => switch (i) {
        0 => const AutomixGlyph(size: 40),
        2 => const ConnectGlyph(size: 40),
        _ => CustomPaint(size: const Size.square(40), painter: i == 1 ? _LyricsPainter() : _ChipPainter(check: 1)),
      };

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final (title, text) = _Features.items[_i];
    return Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
      ConstrainedBox(
        constraints: const BoxConstraints(minHeight: 150),
        child: AnimatedSwitcher(
          duration: MediaQuery.disableAnimationsOf(context) ? Duration.zero : VelaMotion.slow,
          layoutBuilder: (current, previous) => Stack(alignment: Alignment.bottomLeft, children: [...previous, ?current]),
          transitionBuilder: (child, a) => FadeTransition(
            opacity: a,
            child: AnimatedBuilder(animation: a, builder: (context, child) => Transform.translate(offset: Offset(0, 8 * (1 - a.value)), child: child), child: child),
          ),
          child: Column(
            key: ValueKey(_i),
            crossAxisAlignment: CrossAxisAlignment.start,
            mainAxisSize: MainAxisSize.min,
            children: [
              _icon(_i),
              const SizedBox(height: 10),
              Text(title, style: VelaTypography.title.copyWith(fontSize: 22, letterSpacing: -0.4, color: c.textPrimary)),
              const SizedBox(height: 4),
              Text(text, style: VelaTypography.meta.copyWith(fontSize: 12.5, height: 1.45, color: c.textSecondary)),
            ],
          ),
        ),
      ),
      const SizedBox(height: 14),
      Row(children: [
        for (var i = 0; i < _Features.items.length; i++)
          AnimatedContainer(
            duration: VelaMotion.base,
            margin: const EdgeInsets.only(right: 5),
            width: i == _i ? 16 : 5,
            height: 5,
            decoration: BoxDecoration(color: i == _i ? c.brandAmber : const Color(0xFF3F3F46), borderRadius: BorderRadius.circular(3)),
          ),
      ]),
    ]);
  }
}

/// A dalszöveg jele: sorok és egy hangjegy, spektrumszínű vonallal.
class _LyricsPainter extends CustomPainter {
  @override
  void paint(Canvas canvas, Size size) {
    canvas.scale(size.width / 24);
    final p = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.8
      ..strokeCap = StrokeCap.round
      ..shader = _spectrumGradient.createShader(const Rect.fromLTWH(4, 6, 17, 13));
    canvas
      ..drawLine(const Offset(4, 6), const Offset(20, 6), p)
      ..drawLine(const Offset(4, 11), const Offset(16, 11), p)
      ..drawLine(const Offset(4, 16), const Offset(12, 16), p)
      ..drawCircle(const Offset(18, 17), 2.2, p)
      ..drawLine(const Offset(20.2, 17), const Offset(20.2, 10), p);
  }

  @override
  bool shouldRepaint(_LyricsPainter old) => false;
}
