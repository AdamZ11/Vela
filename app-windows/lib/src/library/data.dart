import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:vela_api/vela_api.dart';

import '../login/splash.dart';
import '../server/connection.dart';
import '../server/session.dart';
import '../settings.dart';

/// Egy zenetár-kérés: a hálózati hibát és a 401-et a kapcsolatfigyelő is megtudja.
Future<T> load<T>(Ref ref, Future<T> Function(VelaClient api) f) async {
  ref.watch(libraryEpochProvider);
  final api = ref.watch(apiProvider);
  try {
    return await f(api);
  } catch (e) {
    ref.read(connectionProvider.notifier).reportFailure(e);
    rethrow;
  }
}

final homeProvider = FutureProvider<Home>((ref) async {
  final home = await load(ref, (api) => api.home(limit: 18));
  rememberSplashCovers(ref.read(preferencesProvider), [
    home.continueListening?.album.cover,
    ...home.recentlyAdded.map((a) => a.cover),
    ...home.recentlyPlayed.map((a) => a.cover),
  ]);
  return home;
});

final serverInfoProvider = FutureProvider<ServerInfo>((ref) => load(ref, (api) => api.serverInfo()));

final albumDetailProvider = FutureProvider.autoDispose.family<AlbumDetail, (int, int?)>((ref, arg) {
  final link = ref.keepAlive();
  final timer = Timer(const Duration(minutes: 3), link.close);
  ref.onDispose(timer.cancel);
  return load(ref, (api) => api.album(arg.$1, versionId: arg.$2));
});

final searchProvider = FutureProvider.autoDispose.family<SearchResult, String>((ref, q) async {
  if (q.trim().isEmpty) return const SearchResult(artists: [], albums: [], tracks: []);
  return load(ref, (api) => api.search(q.trim(), limit: 30));
});

final mySessionsProvider = FutureProvider.autoDispose<List<Session>>((ref) => load(ref, (api) => api.mySessions()));

/// A kedvencek (azonosítók); a szív azonnal vált, hibánál visszaáll.
final favoritesProvider = AsyncNotifierProvider<FavoritesController, FavoriteIds>(FavoritesController.new);

class FavoritesController extends AsyncNotifier<FavoriteIds> {
  @override
  Future<FavoriteIds> build() => load(ref, (api) => api.favorites());

  Future<void> toggleTrack(int id) => _toggle(id, track: true);
  Future<void> toggleAlbum(int id) => _toggle(id, track: false);

  Future<void> _toggle(int id, {required bool track}) async {
    final cur = state.value ?? const FavoriteIds(tracks: {}, albums: {});
    final set = {...(track ? cur.tracks : cur.albums)};
    final on = !set.contains(id);
    on ? set.add(id) : set.remove(id);
    state = AsyncData(track ? FavoriteIds(tracks: set, albums: cur.albums) : FavoriteIds(tracks: cur.tracks, albums: set));
    try {
      final api = ref.read(apiProvider);
      await (track ? api.setFavoriteTrack(id, on) : api.setFavoriteAlbum(id, on));
    } catch (e) {
      state = AsyncData(cur);
      ref.read(connectionProvider.notifier).reportFailure(e);
      rethrow;
    }
  }
}

/// Fokozatosan töltődő lista (albumok, dalok): görgetéskor kéri a következő oldalt.
class PagedList<T> extends ChangeNotifier {
  PagedList(this._fetch, {this.pageSize = 120});

  final Future<Page<T>> Function(int offset, int limit) _fetch;
  final int pageSize;
  final items = <T>[];
  int? total;
  Object? error;
  bool _loading = false;
  bool _disposed = false;
  int _generation = 0;

  bool get loading => _loading;
  bool get done => total != null && items.length >= total!;
  bool get isEmpty => total == 0;

  Future<void> more() async {
    if (_loading || done) return;
    _loading = true;
    error = null;
    _notify();
    final gen = _generation;
    try {
      final page = await _fetch(items.length, pageSize);
      if (gen != _generation || _disposed) return;
      items.addAll(page.items);
      total = page.total;
    } catch (e) {
      if (gen != _generation || _disposed) return;
      error = e;
    } finally {
      if (gen == _generation) _loading = false;
      _notify();
    }
  }

  /// Újrakezdi (más szűrő vagy rendezés).
  Future<void> reset() {
    _generation++;
    items.clear();
    total = null;
    error = null;
    _loading = false;
    _notify();
    return more();
  }

  void _notify() {
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }
}
