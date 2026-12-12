/// A telepítő logikája: telepítés, frissítés és eltávolítás. A rendszeroldali lépések
/// (parancsikon, „Telepített alkalmazások”) a [SystemIntegration] mögött vannak, így a
/// fájlműveletek tesztelhetők.
///
/// A telepítő (`Vela-Setup-x.y.z.exe`) egy ideiglenes mappába bontja ki az appot, és onnan
/// indítja `--telepites` kapcsolóval: ez a mappa a forrás. A frissítés ugyanez, csak kérdés
/// nélkül fut, és előbb megvárja, hogy a régi Vela kilépjen.
library;

import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:vela_engine/system.dart' as sys;
import 'package:vela_engine/vela_engine.dart' show RustMediaLibrary, discoverServers;

import '../version.dart';

/// Méret magyarul: `118 MB`, `2,4 GB`.
String formatSize(int b) {
  if (b >= 1 << 30) return '${(b / (1 << 30)).toStringAsFixed(1).replaceAll('.', ',')} GB';
  if (b >= 1 << 20) return '${(b / (1 << 20)).round()} MB';
  if (b >= 1 << 10) return '${(b / (1 << 10)).round()} kB';
  return '$b B';
}

/// A telepítés jelölőfájlja az app mappájában: ebből tudja a Vela, hogy telepítve van (és a
/// frissítő, hogy a telepítés milyen beállításokkal készült).
const installMarker = 'telepites.json';

/// A „Telepített alkalmazások” bejegyzésének kulcsa.
const uninstallKey = 'Vela';

/// Az app indításának módja a parancssor alapján.
enum SetupKind { install, update, uninstall }

/// A telepítő kapcsolói.
final class SetupArgs {
  const SetupArgs({required this.kind, this.target, this.waitPid, this.source, this.withoutSystem = false});

  final SetupKind kind;

  /// A telepítés helye (`--hely`); frissítéskor kötelező.
  final String? target;

  /// Frissítéskor a régi Vela folyamata (`--var`): ennek kilépését várja meg.
  final int? waitPid;

  /// A telepítő `.exe` útja (`--forras`), csak tájékoztatásul.
  final String? source;

  /// `--rendszer-nelkul`: parancsikon és bejegyzés nélkül (próbatelepítéshez).
  final bool withoutSystem;

  /// `null`, ha a Vela rendesen indul (nem telepítő módban).
  static SetupArgs? parse(List<String> args) {
    String? value(String name) {
      final i = args.indexOf(name);
      return i >= 0 && i + 1 < args.length ? args[i + 1] : null;
    }

    final kind = args.contains('--eltavolitas')
        ? SetupKind.uninstall
        : args.contains('--frissites')
            ? SetupKind.update
            : args.contains('--telepites')
                ? SetupKind.install
                : null;
    if (kind == null) return null;
    return SetupArgs(
      kind: kind,
      target: value('--hely'),
      waitPid: int.tryParse(value('--var') ?? ''),
      source: value('--forras'),
      withoutSystem: args.contains('--rendszer-nelkul'),
    );
  }
}

/// A jelölőfájl tartalma.
final class InstallInfo {
  const InstallInfo({required this.version, this.desktopShortcut = false});

  final String version;
  final bool desktopShortcut;

  Map<String, Object?> toJson() => {'version': version, 'desktopShortcut': desktopShortcut, 'installedAt': DateTime.now().toUtc().toIso8601String()};

  static InstallInfo? read(Directory dir) {
    try {
      final json = jsonDecode(File('${dir.path}${Platform.pathSeparator}$installMarker').readAsStringSync()) as Map<String, Object?>;
      return InstallInfo(version: json['version'] as String? ?? '?', desktopShortcut: json['desktopShortcut'] == true);
    } on Object {
      return null;
    }
  }

  /// A futó Vela telepítve van-e (a mappájában van-e jelölőfájl).
  static InstallInfo? ofRunningApp() => read(File(Platform.resolvedExecutable).parent);
}

/// Egy szerver a hálózaton (a „Kész” képernyőn).
typedef SetupServer = ({String name, String host, int port});

/// A gép alapértelmezett kimenete (a „Kész” képernyőn).
typedef SetupOutput = ({String name, bool asio});

/// A rendszeroldali lépések (Windowson a motor hídján át).
abstract interface class SystemIntegration {
  Future<String> knownFolder(String name);
  Future<void> createShortcut({required String path, required String target, required String workingDir});
  Future<void> register({required String installDir, required String exe, required int sizeKb});
  Future<void> unregister();
  Future<String?> installedLocation();
  Future<String?> installedVersion();
  bool processRunning(int pid);

  /// Az adott mappából futó folyamatok (a telepítőt kivéve): fut-e a telepített Vela.
  List<int> processesIn(String dir);

  /// A folyamat szabályos bezárása (mintha az ablakát zárnák be); `true`, ha kilépett.
  Future<bool> closeProcess(int pid);

  /// Szabad hely bájtban a [path] meghajtóján.
  int? freeSpace(String path);

  /// Vela-szerverek a helyi hálózaton (mDNS).
  Future<List<SetupServer>> findServers();

  /// Az alapértelmezett kimenet (a hangmotor eszközlistájából).
  Future<SetupOutput?> defaultOutput();

  /// Az app indítása leválasztva (a telepítő kiléphet).
  Future<void> launch(String exe, {List<String> args = const []});

  /// A mappa törlése, miután ez a folyamat kilépett (eltávolításkor az app a saját mappájából fut).
  Future<void> deleteAfterExit(String dir);
}

/// Hol tart a telepítés.
final class InstallProgress {
  const InstallProgress(this.step, {this.done = 0, this.total = 0, this.file});
  final InstallStep step;
  final int done;
  final int total;
  final String? file;

  double get fraction => total == 0 ? 0 : (done / total).clamp(0.0, 1.0);
}

enum InstallStep { waiting, copying, finishing, shortcuts, registering, done }

/// A felhasználó megszakította (a régi telepítés érintetlen).
final class InstallCancelled implements Exception {
  const InstallCancelled();
}

/// Hiba, amelyet a felhasználónak is meg kell mutatni (magyarul), a kódjával együtt.
final class InstallError implements Exception {
  const InstallError(this.message, {this.code = 'VELA-E-HIBA'});
  final String message;
  final String code;
  @override
  String toString() => message;
}

/// Nem `final`: a tesztek (és a képernyőképek) egy helyettesítővel adhatnak haladást.
class Installer {
  Installer(this.system, {this.withoutSystem = false, Duration? lockWait, Duration? exitWait})
      : lockWait = lockWait ?? const Duration(seconds: 10),
        exitWait = exitWait ?? const Duration(seconds: 30);

  final SystemIntegration system;
  final bool withoutSystem;

  /// Ennyi ideig próbálja újra, ha a régi mappa foglalt (pl. a Vela még fut).
  final Duration lockWait;

  /// Frissítéskor ennyit vár a régi Vela kilépésére.
  final Duration exitWait;

  static String get _sep => Platform.pathSeparator;

  /// A mappa mérete bájtban (ha nincs, nulla).
  static int folderSize(String dir) {
    final d = Directory(dir);
    if (!d.existsSync()) return 0;
    var total = 0;
    try {
      for (final e in d.listSync(recursive: true, followLinks: false)) {
        if (e is File) total += e.lengthSync();
      }
    } on FileSystemException {
      // Ami nem olvasható, kimarad a becslésből.
    }
    return total;
  }

  /// Az alapértelmezett hely: `%LOCALAPPDATA%\Programs\Vela`.
  Future<String> defaultTarget() async {
    final registered = await system.installedLocation();
    if (registered != null && registered.isNotEmpty) return registered;
    return '${await system.knownFolder('user_program_files')}${_sep}Vela';
  }

  /// A választott mappa: ha nem a Vela saját mappája, alá kerül egy `Vela` mappa (így nem
  /// írunk felül, és eltávolításkor nem törlünk egy idegen mappát).
  static String normalizeTarget(String chosen) {
    var path = chosen.trim();
    while (path.length > 3 && (path.endsWith(r'\') || path.endsWith('/'))) {
      path = path.substring(0, path.length - 1);
    }
    final name = path.split(RegExp(r'[\\/]')).last.toLowerCase();
    if (name == 'vela' || InstallInfo.read(Directory(path)) != null) return path;
    return '$path${_sep}Vela';
  }

  /// A [source] mappa (a kibontott app) telepítése a [target]-be. A régi telepítés csak a
  /// végén cserélődik le: előbb egy mellette lévő `.uj` mappába másol. Másolás közben
  /// megszakítható ([cancelled]); utána már nem.
  Stream<InstallProgress> install({
    required String source,
    required String target,
    required bool desktopShortcut,
    bool startMenu = true,
    int? waitPid,
    bool Function()? cancelled,
  }) async* {
    final targetDir = Directory(target);
    if (targetDir.existsSync() &&
        InstallInfo.read(targetDir) == null &&
        !File('$target${_sep}vela.exe').existsSync() &&
        targetDir.listSync().isNotEmpty) {
      throw InstallError('A(z) $target mappa nem üres, és nem a Vela mappája. Válassz másikat.', code: 'VELA-E-MAPPA');
    }
    if (waitPid != null) {
      yield const InstallProgress(InstallStep.waiting);
      final until = DateTime.now().add(exitWait);
      while (system.processRunning(waitPid)) {
        if (DateTime.now().isAfter(until)) throw const InstallError('A Vela nem lépett ki. Zárd be, és indítsd újra a frissítést.', code: 'VELA-E-KILEPES');
        await Future<void>.delayed(const Duration(milliseconds: 200));
      }
    }

    final files = <File>[];
    var total = 0;
    for (final e in Directory(source).listSync(recursive: true, followLinks: false)) {
      if (e is File) {
        files.add(e);
        total += e.lengthSync();
      }
    }
    final staging = Directory('$target.uj');
    if (staging.existsSync()) staging.deleteSync(recursive: true);
    staging.createSync(recursive: true);
    var done = 0;
    yield InstallProgress(InstallStep.copying, done: 0, total: total);
    for (final f in files) {
      if (cancelled?.call() ?? false) {
        staging.deleteSync(recursive: true);
        throw const InstallCancelled();
      }
      final rel = f.path.substring(source.length).replaceFirst(RegExp(r'^[\\/]'), '');
      final dest = File('${staging.path}$_sep$rel');
      dest.parent.createSync(recursive: true);
      await f.copy(dest.path);
      done += f.lengthSync();
      yield InstallProgress(InstallStep.copying, done: done, total: total, file: rel);
    }
    if (cancelled?.call() ?? false) {
      staging.deleteSync(recursive: true);
      throw const InstallCancelled();
    }
    File('${staging.path}$_sep$installMarker')
        .writeAsStringSync(const JsonEncoder.withIndent('  ').convert(InstallInfo(version: velaVersion, desktopShortcut: desktopShortcut).toJson()));

    yield InstallProgress(InstallStep.finishing, done: total, total: total);
    await _swap(staging, targetDir);

    final exe = '$target${_sep}vela.exe';
    if (!withoutSystem) {
      yield InstallProgress(InstallStep.shortcuts, done: total, total: total);
      final menu = '${await system.knownFolder('programs')}${_sep}Vela.lnk';
      if (startMenu) {
        await system.createShortcut(path: menu, target: exe, workingDir: target);
      } else if (File(menu).existsSync()) {
        File(menu).deleteSync();
      }
      final desktop = '${await system.knownFolder('desktop')}${_sep}Vela.lnk';
      if (desktopShortcut) {
        await system.createShortcut(path: desktop, target: exe, workingDir: target);
      } else if (File(desktop).existsSync()) {
        File(desktop).deleteSync();
      }
      yield InstallProgress(InstallStep.registering, done: total, total: total);
      await system.register(installDir: target, exe: exe, sizeKb: (total / 1024).ceil());
    }
    yield InstallProgress(InstallStep.done, done: total, total: total);
  }

  /// A régi mappa félreállítása és az új a helyére. Ha a régi foglalt (fut a Vela), vár egy
  /// ideig; ha akkor sem megy, hibát ad (a régi telepítés érintetlen marad).
  Future<void> _swap(Directory staging, Directory target) async {
    final old = Directory('${target.path}.regi');
    if (old.existsSync()) {
      try {
        old.deleteSync(recursive: true);
      } on FileSystemException {
        // Egy korábbi félbehagyott csere maradéka: majd legközelebb.
      }
    }
    if (target.existsSync()) {
      final until = DateTime.now().add(lockWait);
      while (true) {
        try {
          target.renameSync(old.existsSync() ? '${old.path}-${DateTime.now().millisecondsSinceEpoch}' : old.path);
          break;
        } on FileSystemException {
          if (DateTime.now().isAfter(until)) {
            staging.deleteSync(recursive: true);
            throw const InstallError('A Vela fut, ezért a mappája nem cserélhető. Zárd be a Velát, és próbáld újra.', code: 'VELA-E-FUT');
          }
          await Future<void>.delayed(const Duration(milliseconds: 300));
        }
      }
    }
    staging.renameSync(target.path);
    for (final leftover in target.parent.listSync().whereType<Directory>()) {
      final name = leftover.path.split(RegExp(r'[\\/]')).last;
      final base = target.path.split(RegExp(r'[\\/]')).last;
      if (name.startsWith('$base.regi')) {
        try {
          leftover.deleteSync(recursive: true);
        } on FileSystemException {
          // Valami még fogja (pl. a víruskereső): nem baj, a következő frissítés törli.
        }
      }
    }
  }

  /// Eltávolítás: parancsikonok, bejegyzés, a kért adatmappák ([removeDirs]: beállítások,
  /// gyorsítótár); az app mappája a kilépés után törlődik.
  Future<void> uninstall({required String installDir, List<String> removeDirs = const []}) async {
    // Csak a telepítő által létrehozott mappát töröljük (pl. egy fejlesztői buildet soha).
    if (InstallInfo.read(Directory(installDir)) == null) throw notInstalled(installDir);
    if (!withoutSystem) {
      for (final folder in ['programs', 'desktop']) {
        final lnk = File('${await system.knownFolder(folder)}${_sep}Vela.lnk');
        if (lnk.existsSync()) lnk.deleteSync();
      }
      await system.unregister();
    }
    for (final d in removeDirs) {
      final dir = Directory(d);
      if (dir.existsSync()) {
        try {
          dir.deleteSync(recursive: true);
        } on FileSystemException {
          // Ami foglalt, marad; az app mappája úgyis törlődik.
        }
      }
    }
    await system.deleteAfterExit(installDir);
  }
}

/// A mappa nem a telepítő által létrehozott Vela-mappa (nincs benne jelölőfájl).
InstallError notInstalled(String dir) =>
    InstallError('A(z) $dir nem a telepített Vela mappája, ezért nem törlöm.', code: 'VELA-E-NEMTELEPITETT');

/// A valódi rendszeroldali lépések (Windows).
final class WindowsIntegration implements SystemIntegration {
  const WindowsIntegration();

  @override
  Future<String> knownFolder(String name) => sys.knownFolder(name: name);

  @override
  Future<void> createShortcut({required String path, required String target, required String workingDir}) =>
      sys.createShortcut(path: path, target: target, arguments: '', workingDir: workingDir, description: 'Vela – audiofil zenelejátszó');

  @override
  Future<void> register({required String installDir, required String exe, required int sizeKb}) => sys.registerUninstall(
        key: uninstallKey,
        entry: sys.UninstallEntry(
          displayName: 'Vela',
          displayVersion: velaVersion,
          publisher: 'Vela',
          installLocation: installDir,
          displayIcon: exe,
          uninstallString: '"$exe" --eltavolitas',
          estimatedSizeKb: sizeKb,
        ),
      );

  @override
  Future<void> unregister() => sys.unregisterUninstall(key: uninstallKey);

  @override
  Future<String?> installedLocation() => sys.uninstallLocation(key: uninstallKey);

  @override
  Future<String?> installedVersion() => sys.uninstallVersion(key: uninstallKey);

  @override
  bool processRunning(int pid) => sys.processRunning(pid: pid);

  @override
  List<int> processesIn(String dir) => [for (final p in sys.processesIn(dir: dir)) p];

  @override
  Future<bool> closeProcess(int pid) => sys.closeProcess(pid: pid, timeoutMs: 8000);

  @override
  int? freeSpace(String path) => sys.freeSpace(path: path)?.toInt();

  @override
  Future<List<SetupServer>> findServers() async {
    try {
      final found = await discoverServers(timeoutMs: 2500);
      return [for (final s in found) (name: s.name, host: s.host, port: s.port)];
    } on Object {
      return const [];
    }
  }

  @override
  Future<SetupOutput?> defaultOutput() async {
    try {
      final devices = await const RustMediaLibrary().listDevices();
      final d = devices.where((d) => d.isDefault).firstOrNull ?? devices.firstOrNull;
      return d == null ? null : (name: d.name, asio: d.asio);
    } on Object {
      return null;
    }
  }

  @override
  Future<void> launch(String exe, {List<String> args = const []}) async {
    await Process.start(exe, args, workingDirectory: File(exe).parent.path, mode: ProcessStartMode.detached);
  }

  @override
  Future<void> deleteAfterExit(String dir) async {
    // Egy kis parancsfájl várja meg, hogy kilépjünk, törli a mappát, majd önmagát. Ablak nélkül
    // fut (leválasztott folyamat). UTF-8, hogy az ékezetes utak is jók legyenek.
    final script = File('${Directory.systemTemp.path}${Platform.pathSeparator}vela-eltavolitas-$pid.cmd');
    script.writeAsStringSync([
      '@echo off',
      'chcp 65001 >nul',
      'for /l %%i in (1,1,30) do (',
      '  if exist "$dir" (',
      '    ping -n 2 127.0.0.1 >nul',
      '    rmdir /s /q "$dir" 2>nul',
      '  )',
      ')',
      'del "%~f0"',
    ].join('\r\n'));
    await Process.start('cmd.exe', ['/c', script.path], mode: ProcessStartMode.detached);
  }
}
