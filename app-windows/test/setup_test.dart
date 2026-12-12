import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:vela/src/setup/installer.dart';
import 'package:vela/src/version.dart';

import 'setup_fakes.dart';

void main() {
  late Directory root;
  late FakeSystem system;
  late Directory source;

  setUp(() {
    root = Directory.systemTemp.createTempSync('vela-telepito-teszt');
    system = FakeSystem(root);
    source = makeSource(root);
  });
  tearDown(() {
    try {
      root.deleteSync(recursive: true);
    } on FileSystemException {
      // Windows néha még fogja: a rendszer ideiglenes mappája úgyis takarít.
    }
  });

  String target([String name = 'Vela']) => '${root.path}${sep}Programs$sep$name';

  group('kapcsolók', () {
    test('rendes indításkor nincs telepítő mód', () {
      expect(SetupArgs.parse(const []), isNull);
      expect(SetupArgs.parse(const ['--valami']), isNull);
    });

    test('telepítés, frissítés, eltávolítás', () {
      final install = SetupArgs.parse(const ['--telepites', '--forras', r'C:\Letöltések\Vela-Setup-0.1.0.exe'])!;
      expect(install.kind, SetupKind.install);
      expect(install.source, r'C:\Letöltések\Vela-Setup-0.1.0.exe');
      expect(install.withoutSystem, isFalse);

      final update = SetupArgs.parse(const ['--frissites', '--var', '4242', '--hely', r'D:\Programok\Vela'])!;
      expect(update.kind, SetupKind.update);
      expect(update.waitPid, 4242);
      expect(update.target, r'D:\Programok\Vela');

      expect(SetupArgs.parse(const ['--eltavolitas'])!.kind, SetupKind.uninstall);
      expect(SetupArgs.parse(const ['--telepites', '--rendszer-nelkul'])!.withoutSystem, isTrue);
    });
  });

  test('a választott mappa alá kerül egy Vela mappa (idegen mappát nem írunk felül)', () {
    expect(Installer.normalizeTarget(r'D:\Programok'), r'D:\Programok\Vela');
    expect(Installer.normalizeTarget(r'D:\Programok\'), r'D:\Programok\Vela');
    expect(Installer.normalizeTarget(r'D:\Programok\Vela\'), r'D:\Programok\Vela');
    final marked = Directory('${root.path}${sep}Sajat')..createSync();
    File('${marked.path}$sep$installMarker').writeAsStringSync('{"version":"0.1.0"}');
    expect(Installer.normalizeTarget(marked.path), marked.path);
  });

  test('méret magyarul', () {
    expect(formatSize(512), '512 B');
    expect(formatSize(120 << 20), '120 MB');
    expect(formatSize((2.4 * (1 << 30)).round()), '2,4 GB');
  });

  test('a verzió egyezik a pubspec-kel', () {
    final pubspec = File('pubspec.yaml').readAsStringSync();
    final version = RegExp(r'^version:\s*([0-9.]+)', multiLine: true).firstMatch(pubspec)![1];
    expect(velaVersion, version);
  });

  group('telepítés', () {
    test('üres helyre: fájlok, jelölő, parancsikonok, bejegyzés', () async {
      final steps = <InstallStep>[];
      await for (final p in Installer(system).install(source: source.path, target: target(), desktopShortcut: true)) {
        if (steps.isEmpty || steps.last != p.step) steps.add(p.step);
      }
      expect(steps, [InstallStep.copying, InstallStep.finishing, InstallStep.shortcuts, InstallStep.registering, InstallStep.done]);
      expect(File('${target()}${sep}vela.exe').lengthSync(), 4096);
      expect(File('${target()}${sep}data${sep}flutter_assets${sep}AssetManifest.bin').existsSync(), isTrue);
      final info = jsonDecode(File('${target()}$sep$installMarker').readAsStringSync()) as Map<String, Object?>;
      expect(info['version'], velaVersion);
      expect(info['desktopShortcut'], isTrue);
      expect(InstallInfo.read(Directory(target()))!.desktopShortcut, isTrue);
      expect(system.calls, ['shortcut programs', 'shortcut desktop', 'register']);
      expect(File('${system.folder('programs')}${sep}Vela.lnk').existsSync(), isTrue);
      expect(Directory('${target()}.uj').existsSync(), isFalse);
    });

    test('a régi telepítés helyére kerül; az asztali ikon kérésre eltűnik', () async {
      Directory(target()).createSync(recursive: true);
      File('${target()}${sep}regi.txt').writeAsStringSync('régi');
      File('${target()}$sep$installMarker').writeAsStringSync('{"version":"0.0.9","desktopShortcut":true}');
      final desktop = File('${await system.knownFolder('desktop')}${sep}Vela.lnk')..writeAsStringSync('régi');
      await Installer(system).install(source: source.path, target: target(), desktopShortcut: false).drain<void>();
      expect(File('${target()}${sep}regi.txt').existsSync(), isFalse);
      expect(File('${target()}${sep}vela.exe').existsSync(), isTrue);
      expect(desktop.existsSync(), isFalse);
      expect(Directory('${target()}.regi').existsSync(), isFalse);
      expect(InstallInfo.read(Directory(target()))!.version, velaVersion);
    });

    test('idegen, nem üres mappába nem telepít', () async {
      Directory(target()).createSync(recursive: true);
      File('${target()}${sep}fontos.txt').writeAsStringSync('ne töröld');
      await expectLater(
        Installer(system).install(source: source.path, target: target(), desktopShortcut: false).drain<void>(),
        throwsA(isA<InstallError>().having((e) => e.code, 'kód', 'VELA-E-MAPPA')),
      );
      expect(File('${target()}${sep}fontos.txt').readAsStringSync(), 'ne töröld');
    });

    test('másolás közben megszakítható; a régi telepítés érintetlen', () async {
      Directory(target()).createSync(recursive: true);
      File('${target()}${sep}vela.exe').writeAsStringSync('régi');
      var copied = 0;
      final stream = Installer(system).install(source: source.path, target: target(), desktopShortcut: false, cancelled: () => copied >= 2);
      await expectLater(
        stream.forEach((p) {
          if (p.file != null) copied++;
        }),
        throwsA(isA<InstallCancelled>()),
      );
      expect(File('${target()}${sep}vela.exe').readAsStringSync(), 'régi');
      expect(Directory('${target()}.uj').existsSync(), isFalse);
      expect(system.calls, isEmpty);
    });

    test('frissítés: megvárja, hogy a régi Vela kilépjen', () async {
      system.running.add(4242);
      system.exitAfter = 2;
      final steps = <InstallStep>[];
      await for (final p in Installer(system).install(source: source.path, target: target(), desktopShortcut: false, waitPid: 4242)) {
        if (steps.isEmpty || steps.last != p.step) steps.add(p.step);
      }
      expect(steps.first, InstallStep.waiting);
      expect(steps.last, InstallStep.done);
      expect(system.running, isEmpty);
    });

    test('frissítés: ha a régi Vela nem lép ki, hibát ad', () async {
      system.running.add(4242);
      system.exitAfter = 1 << 30;
      final installer = Installer(system, exitWait: const Duration(milliseconds: 300));
      await expectLater(
        installer.install(source: source.path, target: target(), desktopShortcut: false, waitPid: 4242).drain<void>(),
        throwsA(isA<InstallError>().having((e) => e.code, 'kód', 'VELA-E-KILEPES')),
      );
      expect(Directory(target()).existsSync(), isFalse);
    });

    test('rendszer nélkül (próbatelepítés): se parancsikon, se bejegyzés', () async {
      final steps = <InstallStep>{};
      await for (final p in Installer(system, withoutSystem: true).install(source: source.path, target: target(), desktopShortcut: true)) {
        steps.add(p.step);
      }
      expect(steps, isNot(contains(InstallStep.shortcuts)));
      expect(system.calls, isEmpty);
      expect(File('${target()}${sep}vela.exe').existsSync(), isTrue);
    });
  });

  test('eltávolítás: parancsikonok, bejegyzés, a kért adatmappák', () async {
    await Installer(system).install(source: source.path, target: target(), desktopShortcut: true).drain<void>();
    final settings = Directory('${root.path}${sep}AppData${sep}Vela')..createSync(recursive: true);
    final cache = Directory('${root.path}${sep}Local${sep}Vela')..createSync(recursive: true);
    system.calls.clear();
    await Installer(system).uninstall(installDir: target(), removeDirs: [cache.path]);
    expect(File('${system.folder('programs')}${sep}Vela.lnk').existsSync(), isFalse);
    expect(File('${system.folder('desktop')}${sep}Vela.lnk').existsSync(), isFalse);
    expect(cache.existsSync(), isFalse);
    expect(settings.existsSync(), isTrue);
    expect(system.calls, ['unregister', 'deleteAfterExit']);
  });

  test('eltávolítás: csak a telepítő mappáját (jelölőfájl nélkül semmit)', () async {
    final build = Directory('${root.path}${sep}build')..createSync();
    File('${build.path}${sep}vela.exe').writeAsStringSync('fejlesztői build');
    await expectLater(
      Installer(system).uninstall(installDir: build.path),
      throwsA(isA<InstallError>().having((e) => e.code, 'kód', 'VELA-E-NEMTELEPITETT')),
    );
    expect(File('${build.path}${sep}vela.exe').existsSync(), isTrue);
    expect(system.calls, isEmpty);
  });
}
