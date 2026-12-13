import 'package:file_selector/file_selector.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:vela_core/vela_core.dart';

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
