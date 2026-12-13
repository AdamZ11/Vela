/// A beépített frissítő: a GitHub-kiadásokból (Releases) nézi, van-e újabb Vela, letölti a
/// telepítőt, ellenőrzi az SHA-256-ját, és elindítja frissítő módban (az app közben kilép).
library;

import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:crypto/crypto.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:http/http.dart' as http;
import 'package:vela_core/vela_core.dart';

import '../setup/installer.dart';
import '../version.dart';

/// Egy verziószám (`0.2.0`, `v1.0.0`, `1.0.0-rc.1`).
final class Version implements Comparable<Version> {
  const Version(this.major, this.minor, this.patch, [this.pre]);

  final int major;
  final int minor;
  final int patch;

  /// Előzetes kiadás jele (`rc.1`); az ilyen a végleges előtt jön.
  final String? pre;

  static Version? parse(String text) {
    final m = RegExp(r'^v?(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?(?:\+.*)?$').firstMatch(text.trim());
    if (m == null) return null;
    return Version(int.parse(m[1]!), int.parse(m[2]!), int.parse(m[3]!), m[4]);
  }

  @override
  int compareTo(Version o) {
    for (final (a, b) in [(major, o.major), (minor, o.minor), (patch, o.patch)]) {
      if (a != b) return a.compareTo(b);
    }
    if (pre == o.pre) return 0;
    if (pre == null) return 1;
    if (o.pre == null) return -1;
    return pre!.compareTo(o.pre!);
  }

  bool operator >(Version o) => compareTo(o) > 0;

  @override
  bool operator ==(Object other) => other is Version && compareTo(other) == 0;

  @override
  int get hashCode => Object.hash(major, minor, patch, pre);

  @override
  String toString() => '$major.$minor.$patch${pre == null ? '' : '-$pre'}';
}

/// Egy GitHub-kiadás, amelyben van Windows-telepítő.
final class Release {
  const Release({required this.version, required this.notes, required this.page, required this.installer, required this.checksum, required this.size, this.published});

  final Version version;

  /// A kiadás leírása (Markdown).
  final String notes;
  final Uri page;

  /// A `Vela-Setup-x.y.z.exe` és a `.sha256` letöltési címe.
  final Uri installer;
  final Uri checksum;
  final int size;
  final DateTime? published;

  String get fileName => installer.pathSegments.last;
}

/// A frissítő hálózati része.
final class UpdateClient {
  UpdateClient(this._http, {Uri? api}) : api = api ?? Uri.parse('https://api.github.com/repos/$velaRepository/releases?per_page=30');

  final http.Client _http;
  final Uri api;

  static const _headers = {'User-Agent': velaUserAgent, 'Accept': 'application/vnd.github+json', 'X-GitHub-Api-Version': '2022-11-28'};

  /// Csak a saját tároló kiadásaiból tölt le (más címre mutató eszközt nem fogad el).
  bool _trusted(Uri u) =>
      (u.scheme == 'https' && u.host == 'github.com' && u.path.startsWith('/$velaRepository/releases/download/')) ||
      (api.host != 'api.github.com' && u.host == api.host);

  /// A legújabb Windows-kiadás; `null`, ha még nincs, vagy nincs benne telepítő. A tárolóban a
  /// szerver és az Android-app is ad ki (`server-v…`, `android-v…`): ezeket kihagyja, csak a
  /// `windows-v…` (és a régi `v…`) címkéket nézi.
  Future<Release?> latest() async {
    final r = await _http.get(api, headers: _headers).timeout(const Duration(seconds: 20));
    if (r.statusCode == 404) return null;
    if (r.statusCode != 200) throw HttpException('a GitHub ${r.statusCode} kóddal válaszolt');
    final body = jsonDecode(utf8.decode(r.bodyBytes));
    final list = body is List ? body : [body];
    Release? best;
    for (final item in list) {
      if (item is! Map<String, Object?>) continue;
      final release = _windowsRelease(item);
      if (release != null && (best == null || release.version > best.version)) best = release;
    }
    return best;
  }

  /// Egy kiadás, ha Windows-kiadás, végleges, és van benne megbízható telepítő.
  Release? _windowsRelease(Map<String, Object?> json) {
    final tag = RegExp(r'^(?:windows-)?(v\d.*)$').firstMatch(json['tag_name'] as String? ?? '');
    final version = tag == null ? null : Version.parse(tag[1]!);
    if (version == null || json['draft'] == true || json['prerelease'] == true) return null;
    final assets = [for (final a in json['assets'] as List? ?? const []) a as Map<String, Object?>];
    Map<String, Object?>? asset(bool Function(String) test) => assets.where((a) => test(a['name'] as String? ?? '')).firstOrNull;
    final exe = asset((n) => RegExp(r'^Vela-Setup-.*\.exe$').hasMatch(n));
    if (exe == null) return null;
    final sum = asset((n) => n == '${exe['name']}.sha256');
    if (sum == null) return null;
    final installer = Uri.parse(exe['browser_download_url'] as String? ?? '');
    final checksum = Uri.parse(sum['browser_download_url'] as String? ?? '');
    if (!_trusted(installer) || !_trusted(checksum)) return null;
    return Release(
      version: version,
      notes: json['body'] as String? ?? '',
      page: Uri.parse(json['html_url'] as String? ?? 'https://github.com/$velaRepository/releases'),
      installer: installer,
      checksum: checksum,
      size: (exe['size'] as num?)?.toInt() ?? 0,
      published: DateTime.tryParse(json['published_at'] as String? ?? ''),
    );
  }

  /// A telepítő letöltése a [target] fájlba, és az ellenőrzőösszeg egyeztetése. Hiba vagy
  /// eltérés esetén a fájl törlődik.
  Future<File> download(Release release, File target, {void Function(int done, int total)? progress, bool Function()? cancelled}) async {
    final sumResponse = await _http.get(release.checksum, headers: {'User-Agent': velaUserAgent}).timeout(const Duration(seconds: 30));
    if (sumResponse.statusCode != 200) throw HttpException('az ellenőrzőösszeg nem tölthető le (${sumResponse.statusCode})');
    final expected = utf8.decode(sumResponse.bodyBytes).trim().split(RegExp(r'\s+')).first.toLowerCase();
    if (!RegExp(r'^[0-9a-f]{64}$').hasMatch(expected)) throw const FormatException('hibás ellenőrzőösszeg-fájl');

    final request = http.Request('GET', release.installer)..headers['User-Agent'] = velaUserAgent;
    final response = await _http.send(request).timeout(const Duration(seconds: 30));
    if (response.statusCode != 200) throw HttpException('a telepítő nem tölthető le (${response.statusCode})');
    final total = response.contentLength ?? release.size;
    final sink = target.openWrite();
    var done = 0;
    try {
      await for (final chunk in response.stream.timeout(const Duration(seconds: 60))) {
        if (cancelled?.call() ?? false) throw const UpdateCancelled();
        sink.add(chunk);
        done += chunk.length;
        progress?.call(done, total);
      }
      await sink.close();
    } on Object {
      await sink.close();
      if (target.existsSync()) target.deleteSync();
      rethrow;
    }
    final actual = (await sha256.bind(target.openRead()).first).toString();
    if (actual != expected) {
      target.deleteSync();
      throw const UpdateIntegrityError();
    }
    return target;
  }
}

final class UpdateCancelled implements Exception {
  const UpdateCancelled();
}

final class UpdateIntegrityError implements Exception {
  const UpdateIntegrityError();
  @override
  String toString() => 'A letöltött telepítő sérült (az ellenőrzőösszeg nem egyezik).';
}

enum UpdateStatus {
  idle,
  checking,
  upToDate,
  available,
  downloading,

  /// Letöltve és ellenőrizve; a szóló dal végén indul.
  waiting,
  starting,
  failed,
}

final class UpdateState {
  const UpdateState({this.status = UpdateStatus.idle, this.release, this.progress = 0, this.error, this.checkedAt});

  final UpdateStatus status;
  final Release? release;
  final double progress;
  final String? error;
  final DateTime? checkedAt;

  bool get available => release != null && status != UpdateStatus.upToDate;

  /// Van-e mit mutatni a felső sávban (újabb kiadás, letöltés, várakozás).
  bool get pending => release != null && status != UpdateStatus.upToDate && status != UpdateStatus.idle && status != UpdateStatus.checking;

  UpdateState copyWith({UpdateStatus? status, Release? Function()? release, double? progress, String? Function()? error, DateTime? checkedAt}) => UpdateState(
        status: status ?? this.status,
        release: release != null ? release() : this.release,
        progress: progress ?? this.progress,
        error: error != null ? error() : this.error,
        checkedAt: checkedAt ?? this.checkedAt,
      );
}

/// A futó Vela telepítve van-e (különben fejlesztői vagy hordozható példány: a frissítő
/// csak megmutatja a kiadást, letölteni a böngészőben lehet).
final installInfoProvider = Provider<InstallInfo?>((ref) => InstallInfo.ofRunningApp());

final updateClientProvider = Provider<UpdateClient>((ref) {
  final client = http.Client();
  ref.onDispose(client.close);
  return UpdateClient(client);
});

/// Az indítás utáni automatikus keresés késleltetése (tesztben nulla).
final updateCheckDelayProvider = Provider<Duration>((ref) => const Duration(seconds: 20));

/// A frissítő telepítőjének indítása (tesztben felülírható).
typedef UpdateLauncher = Future<void> Function(File installer, List<String> args);
final updateLauncherProvider = Provider<UpdateLauncher>(
  (ref) => (installer, args) async {
    // A telepítő a saját mappájából induljon: ha az app mappájában „állna”, azt nem tudná
    // átnevezni a cseréhez.
    await Process.start(installer.path, args, workingDirectory: installer.parent.path, mode: ProcessStartMode.detached);
    exit(0);
  },
);

const _autoKey = 'update.auto';
const _lastKey = 'update.lastCheck';

/// Automatikus keresés (alapból be).
final autoUpdateProvider = NotifierProvider<AutoUpdate, bool>(AutoUpdate.new);

class AutoUpdate extends Notifier<bool> {
  @override
  bool build() => ref.watch(preferencesProvider).getBool(_autoKey) ?? true;

  Future<void> set(bool on) async {
    state = on;
    await ref.read(preferencesProvider).setBool(_autoKey, on);
  }
}

final updateProvider = NotifierProvider<UpdateController, UpdateState>(UpdateController.new);

class UpdateController extends Notifier<UpdateState> {
  Timer? _timer;
  var _cancel = false;

  /// A letöltött, ellenőrzött telepítő (ha a felhasználó a dal végére vár, vagy meggondolta magát).
  File? _ready;
  ProviderSubscription<PlayerViewState>? _wait;

  @override
  UpdateState build() {
    ref.onDispose(() {
      _timer?.cancel();
      _wait?.close();
    });
    // Telepített példányban indulás után magától is keres (legfeljebb 12 óránként).
    if (ref.read(installInfoProvider) != null && ref.read(autoUpdateProvider)) {
      final last = DateTime.tryParse(ref.read(preferencesProvider).getString(_lastKey) ?? '');
      if (last == null || DateTime.now().difference(last) > const Duration(hours: 12)) {
        _timer = Timer(ref.read(updateCheckDelayProvider), () => check());
      }
    }
    return const UpdateState();
  }

  /// Keresés; [manual]: a felhasználó kérte (a hibát is mutatjuk).
  Future<void> check({bool manual = false}) async {
    if (state.status case UpdateStatus.checking || UpdateStatus.downloading || UpdateStatus.waiting || UpdateStatus.starting) return;
    state = state.copyWith(status: UpdateStatus.checking, error: () => null);
    try {
      final release = await ref.read(updateClientProvider).latest();
      if (!ref.mounted) return;
      final current = Version.parse(velaVersion)!;
      final newer = release != null && release.version > current;
      state = UpdateState(status: newer ? UpdateStatus.available : UpdateStatus.upToDate, release: newer ? release : null, checkedAt: DateTime.now());
      await ref.read(preferencesProvider).setString(_lastKey, DateTime.now().toIso8601String());
    } on Object catch (e) {
      if (!ref.mounted) return;
      state = state.copyWith(status: manual ? UpdateStatus.failed : UpdateStatus.idle, error: () => _message(e), checkedAt: DateTime.now());
    }
  }

  /// Szól-e most valami ezen a gépen (akkor a frissítés megvárhatja a dal végét).
  bool get playingHere {
    final s = ref.read(playerProvider);
    return s.playing && !s.isRemote;
  }

  /// Letöltés, ellenőrzés, és a telepítő indítása frissítő módban (az app kilép). Ha
  /// [atTrackEnd], és épp szól valami, a szóló dal végéig vár.
  Future<void> install({bool atTrackEnd = false}) async {
    final release = state.release;
    final info = ref.read(installInfoProvider);
    if (release == null || info == null) return;
    if (state.status case UpdateStatus.downloading || UpdateStatus.starting) return;
    _stopWaiting();
    var file = _ready;
    if (file == null || !file.existsSync()) {
      _cancel = false;
      state = state.copyWith(status: UpdateStatus.downloading, progress: 0, error: () => null);
      final target = File('${Directory.systemTemp.path}${Platform.pathSeparator}${release.fileName}');
      try {
        file = await ref.read(updateClientProvider).download(
              release,
              target,
              progress: (done, total) {
                if (ref.mounted && total > 0) state = state.copyWith(progress: done / total);
              },
              cancelled: () => _cancel,
            );
      } on UpdateCancelled {
        if (ref.mounted) state = state.copyWith(status: UpdateStatus.available, progress: 0);
        return;
      } on Object catch (e) {
        if (ref.mounted) state = state.copyWith(status: UpdateStatus.failed, error: () => _message(e));
        return;
      }
      if (!ref.mounted) return;
      _ready = file;
    }
    if (atTrackEnd && playingHere) {
      final index = ref.read(playerProvider).index;
      state = state.copyWith(status: UpdateStatus.waiting, progress: 1);
      _wait = ref.listen<PlayerViewState>(playerProvider, (_, next) {
        if (!next.playing || next.index != index) {
          _stopWaiting();
          unawaited(_launch(file!));
        }
      });
      return;
    }
    await _launch(file);
  }

  Future<void> _launch(File installer) async {
    state = state.copyWith(status: UpdateStatus.starting, progress: 1);
    final dir = File(Platform.resolvedExecutable).parent.path;
    try {
      await ref.read(updateLauncherProvider)(installer, ['--frissites', '--var', '$pid', '--hely', dir]);
    } on Object catch (e) {
      if (ref.mounted) state = state.copyWith(status: UpdateStatus.failed, error: () => _message(e));
    }
  }

  void _stopWaiting() {
    _wait?.close();
    _wait = null;
  }

  /// A letöltés megszakítása, vagy a dal végére várakozás lemondása.
  void cancel() {
    _cancel = true;
    if (state.status == UpdateStatus.waiting) {
      _stopWaiting();
      state = state.copyWith(status: UpdateStatus.available);
    }
  }

  static String _message(Object e) => switch (e) {
        UpdateIntegrityError() => e.toString(),
        SocketException() || TimeoutException() || http.ClientException() => 'Nem érhető el a GitHub. Nézd meg a netkapcsolatot.',
        ProcessException(:final message) => 'A telepítő nem indult el: $message',
        HttpException(:final message) => 'Nem sikerült: $message.',
        _ => 'Nem sikerült: $e',
      };
}
