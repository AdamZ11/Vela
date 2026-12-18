import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:vela_api/vela_api.dart';

import 'connection.dart';
import 'session.dart';
import 'settings.dart';
import 'splash_covers.dart';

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

/// A szám megfelelője egy (másik) albumverzió számai között: lemez és sorszám szerint, ha
/// nincs ilyen, a cím szerint (kis- és nagybetű nélkül). `null`, ha nincs meg.
int? matchingTrackIndex(List<Track> tracks, Track t) {
  if (t.trackNo != null) {
    final i = tracks.indexWhere((x) => x.trackNo == t.trackNo && (x.discNo ?? 1) == (t.discNo ?? 1));
    if (i >= 0) return i;
  }
  final title = t.title.trim().toLowerCase();
  final i = tracks.indexWhere((x) => x.title.trim().toLowerCase() == title);
  return i >= 0 ? i : null;
}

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

// Előadók, mappák, listák

final artistDetailProvider = FutureProvider.autoDispose.family<ArtistDetail, int>((ref, id) => load(ref, (api) => api.artist(id)));

/// Az előadó adatai az internetről (Wikipédia-leírás, kép, ország, alakulás éve); `null`, ha
/// nincs. Hiba esetén is `null`: a kártya ilyenkor a zenetár adataival marad.
final artistInfoProvider = FutureProvider.autoDispose.family<ArtistInfo?, int>((ref, id) async {
  try {
    final info = await ref.watch(apiProvider).artistInfo(id);
    // A megtalált adat nem változik: a kártya következő megnyitásakor ne kérdezze újra.
    if (info != null) ref.keepAlive();
    return info;
  } on Object {
    return null;
  }
});

/// Egy előadó összes száma, az újabb albumok elöl (az előadó oldalához és a lejátszásához).
final artistTracksProvider = FutureProvider.autoDispose.family<List<Track>, int>(
  (ref, id) async => (await load(ref, (api) => api.tracks(artistId: id, sort: 'year', limit: 500))).items,
);

/// Az előadó Top 5-je: a legnépszerűbb számai ezen a szerveren; üres, ha még nem hallgatták.
final artistTopTracksProvider = FutureProvider.autoDispose.family<List<Track>, int>(
  (ref, id) => load(ref, (api) => api.artistTopTracks(id, limit: 5)),
);

/// Az előadó videói (klipek, koncertek), a legújabb elöl.
final artistVideosProvider = FutureProvider.autoDispose.family<List<Video>, int>((ref, id) async {
  final all = await ref.watch(videosProvider.future);
  return [for (final v in all) if (v.artistId == id) v];
});

/// Hasonló előadók a zenetárból (az elemzés alapján); üres, ha még nincs elemezve.
final similarArtistsProvider = FutureProvider.autoDispose.family<List<ArtistSummary>, int>(
  (ref, id) => load(ref, (api) => api.similarArtists(id)),
);

/// A videoklipek és koncertek.
final videosProvider = FutureProvider.autoDispose<List<Video>>((ref) => load(ref, (api) => api.videos()));

/// Egy videó a fejezeteivel (koncertnél a számaival).
final videoDetailsProvider = FutureProvider.autoDispose.family<VideoDetails, int>((ref, id) => load(ref, (api) => api.video(id)));

final artistLettersProvider = FutureProvider.autoDispose<List<ArtistLetter>>((ref) => load(ref, (api) => api.artistLetters()));

final browseProvider = FutureProvider.autoDispose.family<BrowseResult, String?>((ref, path) => load(ref, (api) => api.browse(path: path)));

/// A saját listák (oldalsáv, Listák oldal, „Hozzáadás listához”).
final playlistsProvider = FutureProvider<List<PlaylistSummary>>((ref) => load(ref, (api) => api.playlists()));

final playlistDetailProvider = FutureProvider.autoDispose.family<PlaylistDetail, int>((ref, id) => load(ref, (api) => api.playlist(id)));

/// A kedvenc dalok, a legutóbb jelöltek elöl.
final favoriteTracksProvider = FutureProvider.autoDispose<List<Track>>((ref) async => (await load(ref, (api) => api.favoriteTracks())).items);

final playlistActionsProvider = Provider<PlaylistActions>(PlaylistActions.new);

/// A listák módosítása; utána frissül a lista (és az oldalsáv).
class PlaylistActions {
  PlaylistActions(this._ref);
  final Ref _ref;

  Future<T> _run<T>(Future<T> Function(VelaClient api) f) async {
    try {
      return await f(_ref.read(apiProvider));
    } catch (e) {
      _ref.read(connectionProvider.notifier).reportFailure(e);
      rethrow;
    }
  }

  void _changed([int? id]) {
    _ref.invalidate(playlistsProvider);
    if (id != null) _ref.invalidate(playlistDetailProvider(id));
  }

  /// Új lista (foglalt névnél [ApiException] 409-cel).
  Future<PlaylistSummary> create(String name, {List<int> trackIds = const []}) async {
    final p = await _run((api) => api.createPlaylist(name, trackIds: trackIds));
    _changed();
    return p;
  }

  Future<void> rename(int id, String name) async {
    await _run((api) => api.renamePlaylist(id, name));
    _changed(id);
  }

  Future<void> delete(int id) async {
    await _run((api) => api.deletePlaylist(id));
    _ref.invalidate(playlistsProvider);
  }

  Future<void> add(int id, List<int> trackIds, {int? position, bool refresh = true}) async {
    await _run((api) => api.addToPlaylist(id, trackIds, position: position));
    if (refresh) _changed(id);
  }

  /// Eltávolítás és áthelyezés: a listaoldal maga frissül, csak az összesítők kellenek.
  Future<void> remove(int id, int itemId) async {
    await _run((api) => api.removeFromPlaylist(id, itemId));
    _ref.invalidate(playlistsProvider);
  }

  Future<void> move(int id, int itemId, int position) async {
    await _run((api) => api.movePlaylistItem(id, itemId, position));
    _ref.invalidate(playlistsProvider);
  }
}

/// Ilyen nevű lista már van (409).
bool isNameTaken(Object e) => e is ApiException && e.status == 409;
