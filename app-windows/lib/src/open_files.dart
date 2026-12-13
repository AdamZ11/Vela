import 'package:file_selector/file_selector.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'player_controller.dart';

const _audioTypes = XTypeGroup(
  label: 'Hangfájlok',
  extensions: ['flac', 'm4a', 'alac', 'wav', 'aif', 'aiff', 'mka', 'dsf', 'dff'],
);

/// Fájlok kiválasztása és megnyitása (új sor, vagy [append]: a sor végére).
Future<void> pickFiles(WidgetRef ref, {bool append = false}) async {
  final files = await openFiles(acceptedTypeGroups: const [_audioTypes], confirmButtonText: 'Megnyitás');
  if (files.isEmpty) return;
  await ref.read(playerProvider.notifier).openPaths([for (final f in files) f.path], append: append);
}

/// Mappa kiválasztása (almappákkal együtt) és megnyitása.
Future<void> pickFolder(WidgetRef ref, {bool append = false}) async {
  final dir = await getDirectoryPath(confirmButtonText: 'Megnyitás');
  if (dir == null) return;
  await ref.read(playerProvider.notifier).openPaths([dir], append: append);
}

/// A szám címe: a címkéből, vagy ha nincs, a fájlnévből (kiterjesztés nélkül).
String trackTitle(String path, String? tagTitle) {
  if (tagTitle != null && tagTitle.isNotEmpty) return tagTitle;
  final name = path.split(RegExp(r'[\\/]')).last;
  final dot = name.lastIndexOf('.');
  return dot > 0 ? name.substring(0, dot) : name;
}

/// A szám mappájának neve.
String folderName(String path) {
  final parts = path.split(RegExp(r'[\\/]'));
  return parts.length >= 2 ? parts[parts.length - 2] : '';
}
