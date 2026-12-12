import 'dart:io';

import 'package:vela/src/setup/installer.dart';

final sep = Platform.pathSeparator;

/// A rendszeroldal helyettesítője: ismert mappák egy ideiglenes gyökér alatt, a hívások listája.
class FakeSystem implements SystemIntegration {
  FakeSystem(this.root);

  final Directory root;
  final calls = <String>[];

  /// Ezek a folyamatok „futnak” (a frissítés várakozásához); [exitAfter] lekérdezés után kilépnek.
  final running = <int>{};
  var exitAfter = 0;

  /// A célmappából futó Vela-folyamatok; [closeWorks]: bezárásra kilépnek.
  var runningIn = <int>[];
  var closeWorks = true;
  String? installed;
  int? free = 500 << 30;
  List<SetupServer> servers = const [(name: 'Nappali szerver', host: '192.168.1.20', port: 8080)];
  SetupOutput? output = (name: 'Hangszórók (FiiO BTR17)', asio: false);

  String folder(String name) => '${root.path}$sep$name';

  @override
  Future<String> knownFolder(String name) async {
    final d = Directory(folder(name))..createSync(recursive: true);
    return d.path;
  }

  @override
  Future<void> createShortcut({required String path, required String target, required String workingDir}) async {
    File(path).writeAsStringSync(target);
    calls.add('shortcut ${File(path).parent.path.split(sep).last}');
  }

  @override
  Future<void> register({required String installDir, required String exe, required int sizeKb}) async {
    installed = installDir;
    calls.add('register');
  }

  @override
  Future<void> unregister() async => calls.add('unregister');

  @override
  Future<String?> installedLocation() async => installed;

  @override
  Future<String?> installedVersion() async => null;

  @override
  bool processRunning(int pid) {
    if (!running.contains(pid)) return false;
    if (exitAfter-- <= 0) running.remove(pid);
    return true;
  }

  @override
  List<int> processesIn(String dir) => [...runningIn];

  @override
  Future<bool> closeProcess(int pid) async {
    calls.add('close $pid');
    if (closeWorks) runningIn.remove(pid);
    return closeWorks;
  }

  @override
  int? freeSpace(String path) => free;

  @override
  Future<List<SetupServer>> findServers() async => servers;

  @override
  Future<SetupOutput?> defaultOutput() async => output;

  @override
  Future<void> launch(String exe, {List<String> args = const []}) async => calls.add('launch ${exe.split(sep).last}');

  @override
  Future<void> deleteAfterExit(String dir) async => calls.add('deleteAfterExit');
}

/// Egy kibontott „app” mappa néhány fájllal (a telepítő forrása).
Directory makeSource(Directory root) {
  final src = Directory('${root.path}${sep}forras')..createSync(recursive: true);
  File('${src.path}${sep}vela.exe').writeAsBytesSync(List.filled(4096, 7));
  File('${src.path}${sep}vela_engine.dll').writeAsBytesSync(List.filled(8192, 3));
  Directory('${src.path}${sep}data${sep}flutter_assets').createSync(recursive: true);
  File('${src.path}${sep}data${sep}app.so').writeAsBytesSync(List.filled(2048, 1));
  File('${src.path}${sep}data${sep}flutter_assets${sep}AssetManifest.bin').writeAsBytesSync(List.filled(100, 2));
  return src;
}
