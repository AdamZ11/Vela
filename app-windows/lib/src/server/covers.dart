import 'dart:async';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/painting.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:http/http.dart' as http;
import 'package:path_provider/path_provider.dart';

import '../cover_color.dart';
import 'session.dart';

/// A borítók gyorsítótára a lemezen (a borító azonosítója a tartalmából jön, így nem avul el).
final coverCacheDirProvider = FutureProvider<Directory?>((ref) async {
  try {
    final base = await getApplicationCacheDirectory();
    final dir = Directory('${base.path}${Platform.pathSeparator}covers');
    await dir.create(recursive: true);
    return dir;
  } catch (_) {
    return null;
  }
});

/// A borító mérete a kért megjelenítéshez (a szerver 128/256/512/1024-et ad).
int coverSizeFor(double logicalPx, double devicePixelRatio) {
  final px = logicalPx * devicePixelRatio;
  if (px <= 128) return 128;
  if (px <= 256) return 256;
  if (px <= 512) return 512;
  return 1024;
}

/// Egy szerverborító képe: előbb a lemezről, ha nincs, a szerverről (és elmenti).
@immutable
class VelaCoverImage extends ImageProvider<VelaCoverImage> {
  const VelaCoverImage({required this.url, required this.cacheKey, this.cacheDir, this.client});

  final Uri url;

  /// `{azonosító}-{méret}` – a lemezen ez a fájlnév.
  final String cacheKey;
  final Directory? cacheDir;
  final http.Client? client;

  @override
  Future<VelaCoverImage> obtainKey(ImageConfiguration configuration) => SynchronousFuture(this);

  @override
  ImageStreamCompleter loadImage(VelaCoverImage key, ImageDecoderCallback decode) =>
      OneFrameImageStreamCompleter(_load(decode), informationCollector: () => [DiagnosticsProperty('Borító', url)]);

  Future<ImageInfo> _load(ImageDecoderCallback decode) async {
    final bytes = await coverBytes(url: url, cacheKey: cacheKey, cacheDir: cacheDir, client: client);
    final codec = await decode(await ui.ImmutableBuffer.fromUint8List(bytes));
    final frame = await codec.getNextFrame();
    return ImageInfo(image: frame.image);
  }

  @override
  bool operator ==(Object other) => other is VelaCoverImage && other.cacheKey == cacheKey && other.url.authority == url.authority;

  @override
  int get hashCode => Object.hash(cacheKey, url.authority);
}

/// A borító bájtjai a gyorsítótárból vagy a szerverről.
Future<Uint8List> coverBytes({required Uri url, required String cacheKey, Directory? cacheDir, http.Client? client}) async {
  final file = cacheDir == null ? null : File('${cacheDir.path}${Platform.pathSeparator}$cacheKey.img');
  if (file != null && await file.exists()) {
    try {
      return await file.readAsBytes();
    } catch (_) {
      // Sérült vagy épp íródik: letöltjük újra.
    }
  }
  final c = client ?? http.Client();
  try {
    final r = await c.get(url).timeout(const Duration(seconds: 15));
    if (r.statusCode != 200 || r.bodyBytes.isEmpty) throw HttpException('A borító nem tölthető le (${r.statusCode}).', uri: url);
    if (file != null) unawaited(file.writeAsBytes(r.bodyBytes, flush: true).then((_) {}, onError: (_) {}));
    return r.bodyBytes;
  } finally {
    if (client == null) c.close();
  }
}

/// A borító képe a megadott logikai méretben, vagy `null`, ha nincs borító / nincs szerver.
final coverImageProvider = Provider.family<ImageProvider?, (String?, int)>((ref, arg) {
  final (id, size) = arg;
  if (id == null || id.isEmpty) return null;
  final session = ref.watch(sessionProvider).value;
  if (session is! LoggedIn) return null;
  final dir = ref.watch(coverCacheDirProvider).value;
  return VelaCoverImage(url: session.client.coverUri(id, size: size), cacheKey: '$id-$size', cacheDir: dir);
});

/// A borító uralkodó színe a háttérhez (a kis méretű képből).
final serverCoverColorProvider = FutureProvider.autoDispose.family<Color, String>((ref, id) async {
  final session = ref.watch(sessionProvider).value;
  if (session is! LoggedIn) return fallbackCoverColor;
  final dir = await ref.watch(coverCacheDirProvider.future);
  try {
    final bytes = await coverBytes(url: session.client.coverUri(id, size: 128), cacheKey: '$id-128', cacheDir: dir);
    return await dominantColor(bytes) ?? fallbackCoverColor;
  } catch (_) {
    return fallbackCoverColor;
  }
});
