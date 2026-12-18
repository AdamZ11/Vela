import 'dart:async';
import 'dart:convert';

import 'package:http/http.dart' as http;

import 'connect.dart';
import 'models.dart';

/// A szerver hibája (`{"error": {"code", "message"}}`), vagy hálózati hiba.
final class ApiException implements Exception {
  const ApiException(this.status, this.code, this.message);

  /// 0: nem jött válasz (hálózati hiba, időtúllépés).
  final int status;
  final String code;

  /// Magyar, a felületen megjeleníthető üzenet.
  final String message;

  bool get isNetwork => status == 0;
  bool get isUnauthorized => status == 401;

  @override
  String toString() => message;
}

/// A szerver címe a felhasználó beírásából: `vela-01`, `192.168.1.20:8080`,
/// `http://vela.local:8080/` → `http://…:8080`. Port nélkül a 8080-at feltételezi.
Uri? parseServerAddress(String input) {
  var s = input.trim();
  if (s.isEmpty) return null;
  if (!s.contains('://')) s = 'http://$s';
  final u = Uri.tryParse(s);
  if (u == null || u.host.isEmpty || !(u.scheme == 'http' || u.scheme == 'https')) return null;
  return Uri(scheme: u.scheme, host: u.host, port: u.hasPort ? u.port : (u.scheme == 'https' ? 443 : 8080));
}

/// A Vela-szerver API kliense.
class VelaClient {
  VelaClient(this.baseUrl, {this.token, http.Client? httpClient, this.timeout = const Duration(seconds: 15)})
      : _http = httpClient ?? http.Client();

  /// A szerver címe (`http://gép:8080`).
  final Uri baseUrl;

  /// Az app-munkamenet tokenje (`Authorization: Bearer …`).
  String? token;
  final Duration timeout;
  final http.Client _http;

  void close() => _http.close();

  Uri _uri(String path, [Map<String, Object?>? query]) {
    final q = <String, String>{
      for (final e in (query ?? const <String, Object?>{}).entries)
        if (e.value != null) e.key: '${e.value}',
    };
    return baseUrl.replace(path: path, queryParameters: q.isEmpty ? null : q);
  }

  /// A szám hangja (a lejátszónak). `format`: `flac`, `opus256`, `opus128` (átkódolva).
  Uri streamUri(int trackId, {String? format}) => _uri('/api/tracks/$trackId/stream', {'format': format});

  /// A videófájl változatlanul (`Range`-dzsel). Tokent kér: a lejátszónak fejlécben kell átadni.
  ///
  /// A cím a konténer kiterjesztésére végződik (`…/file/video.mkv`): a Windows-lejátszó
  /// ebből ismeri fel a formátumot. [container]: az ffprobe-os név (`matroska,webm`, `mov,mp4,…`).
  Uri videoFileUri(int videoId, {String? container}) {
    final ext = switch (container ?? '') {
      final c when c.startsWith('matroska') => 'mkv',
      final c when c.contains('mp4') => 'mp4',
      final c when c.contains('mpegts') => 'ts',
      final c when c.contains('avi') => 'avi',
      final c when c.contains('webm') => 'webm',
      _ => null,
    };
    return _uri(ext == null ? '/api/videos/$videoId/file' : '/api/videos/$videoId/file/video.$ext');
  }

  /// A videó kivont hangsávja (FLAC); ezt játssza a hangmotor.
  Uri videoAudioUri(int videoId) => _uri('/api/videos/$videoId/audio');

  /// Előnézeti képkocka (JPEG, 320 px) a videó [ms] idejénél; a szerver 5 mp-re kerekít.
  Uri videoFrameUri(int videoId, int ms) => _uri('/api/videos/$videoId/frame', {'ms': ms ~/ 5000 * 5000});

  /// A kérésekhez szükséges fejlécek (videólejátszó, képek), ha van token.
  Map<String, String> get authHeaders => {if (token != null) 'authorization': 'Bearer $token'};

  /// Borítókép; `size`: 128, 256, 512 vagy 1024 (felfelé kerekítve). Token nélkül is elérhető.
  Uri coverUri(String id, {int? size}) => _uri('/api/covers/$id', {'size': size});

  Future<http.Response> _send(String method, String path, {Map<String, Object?>? query, Object? body}) async {
    final req = http.Request(method, _uri(path, query));
    req.headers['accept'] = 'application/json';
    if (token != null) req.headers['authorization'] = 'Bearer $token';
    if (body != null) {
      req.headers['content-type'] = 'application/json';
      req.body = jsonEncode(body);
    }
    try {
      final streamed = await _http.send(req).timeout(timeout);
      return await http.Response.fromStream(streamed).timeout(timeout);
    } on TimeoutException {
      throw const ApiException(0, 'timeout', 'A szerver nem válaszol.');
    } on http.ClientException catch (e) {
      throw ApiException(0, 'network', 'A szerver nem érhető el (${e.message}).');
    } catch (e) {
      if (e is ApiException) rethrow;
      throw ApiException(0, 'network', 'A szerver nem érhető el ($e).');
    }
  }

  static ApiException _error(http.Response r) {
    try {
      final e = (jsonDecode(utf8.decode(r.bodyBytes)) as Json)['error'] as Json;
      return ApiException(r.statusCode, e['code'] as String? ?? 'error', e['message'] as String? ?? 'Hiba (${r.statusCode}).');
    } catch (_) {
      return ApiException(r.statusCode, 'error', 'A szerver hibát adott (${r.statusCode}).');
    }
  }

  Future<Json> _json(String method, String path, {Map<String, Object?>? query, Object? body}) async {
    final r = await _send(method, path, query: query, body: body);
    if (r.statusCode >= 400) throw _error(r);
    return jsonDecode(utf8.decode(r.bodyBytes)) as Json;
  }

  Future<List<dynamic>> _jsonList(String path, {Map<String, Object?>? query}) async {
    final r = await _send('GET', path, query: query);
    if (r.statusCode >= 400) throw _error(r);
    return jsonDecode(utf8.decode(r.bodyBytes)) as List<dynamic>;
  }

  Future<void> _empty(String method, String path, {Object? body}) async {
    final r = await _send(method, path, body: body);
    if (r.statusCode >= 400) throw _error(r);
  }

  // Szerver és fiók

  Future<Health> health() async => Health.fromJson(await _json('GET', '/api/health'));

  /// Belépés jelszóval; az app-munkamenet tokenjét a [token]-be is beírja.
  Future<LoginResult> login(String username, String password, {required String deviceName}) async {
    final r = LoginResult.fromJson(
        await _json('POST', '/api/auth/login', body: {'username': username, 'password': password, 'deviceName': deviceName, 'kind': 'app'}));
    token = r.token;
    return r;
  }

  Future<void> logout() => _empty('POST', '/api/auth/logout');

  Future<Me> me() async => Me.fromJson(await _json('GET', '/api/me'));

  Future<void> changePassword(String current, String next) =>
      _empty('POST', '/api/me/password', body: {'currentPassword': current, 'newPassword': next});

  Future<List<Session>> mySessions() async => [for (final s in await _jsonList('/api/me/sessions')) Session.fromJson(s as Json)];
  Future<void> revokeSession(int id) => _empty('DELETE', '/api/me/sessions/$id');

  Future<ServerInfo> serverInfo() async => ServerInfo.fromJson(await _json('GET', '/api/server'));

  // Kód egy másik eszköznek (bejelentkezve): azzal jelszó nélkül beléphet.

  Future<PairCode> createPairGrant() async => PairCode.fromJson(await _json('POST', '/api/pair/grants'));
  Future<PairGrantStatus> pairGrantStatus(String code) async => PairGrantStatus.fromJson(await _json('GET', '/api/pair/grants/$code'));

  /// Belépés egy másik eszközön kiadott kóddal.
  Future<LoginResult> redeemPairCode(String code, {required String deviceName}) async {
    final r = LoginResult.fromJson(await _json('POST', '/api/pair/redeem', body: {'code': code, 'deviceName': deviceName}));
    token = r.token;
    return r;
  }

  // Egy másik eszköz kérésének jóváhagyása (bejelentkezve)

  Future<PairRequestInfo> pairRequestInfo(String code) async => PairRequestInfo.fromJson(await _json('GET', '/api/pair/requests/$code'));
  Future<void> decidePairRequest(String code, {required bool approve}) => _empty('POST', '/api/pair/requests/$code/${approve ? 'approve' : 'reject'}');

  // Párosítás (ez az eszköz kér kódot, egy bejelentkezett eszköz hagyja jóvá)

  Future<PairRequest> createPairRequest({required String deviceName}) async =>
      PairRequest.fromJson(await _json('POST', '/api/pair/requests', body: {'deviceName': deviceName}));

  Future<PairClaim> claimPairRequest(PairRequest request) async {
    final r = await _send('POST', '/api/pair/requests/claim', body: {'code': request.code, 'secret': request.secret});
    switch (r.statusCode) {
      case 200:
        final login = LoginResult.fromJson(jsonDecode(utf8.decode(r.bodyBytes)) as Json);
        token = login.token;
        return PairApproved(login);
      case 202:
        return const PairPending();
      case 403:
        return const PairRejected();
      case 404:
        return const PairExpired();
      default:
        throw _error(r);
    }
  }

  // Zenetár

  Future<Home> home({int? limit}) async => Home.fromJson(await _json('GET', '/api/home', query: {'limit': limit}));

  Future<Page<AlbumSummary>> albums({String? q, Quality? quality, ReleaseGroup? release, String? sort, int? artistId, int limit = 50, int offset = 0}) async {
    final j = await _json('GET', '/api/albums',
        query: {'q': q, 'quality': quality?.name, 'release': release?.apiName, 'sort': sort, 'artistId': artistId, 'limit': limit, 'offset': offset});
    return Page([for (final a in j['items'] as List) AlbumSummary.fromJson(a as Json)], (j['total'] as num).toInt());
  }

  Future<AlbumDetail> album(int id, {int? versionId}) async => AlbumDetail.fromJson(await _json('GET', '/api/albums/$id', query: {'version': versionId}));

  Future<Page<ArtistSummary>> artists({String? q, String? sort, int limit = 50, int offset = 0}) async {
    final j = await _json('GET', '/api/artists', query: {'q': q, 'sort': sort, 'limit': limit, 'offset': offset});
    return Page([for (final a in j['items'] as List) ArtistSummary.fromJson(a as Json)], (j['total'] as num).toInt());
  }

  Future<ArtistDetail> artist(int id) async => ArtistDetail.fromJson(await _json('GET', '/api/artists/$id'));

  /// Az előadó adatai az internetről (leírás, kép, ország, alakulás éve); `null`, ha nincs (az
  /// admin nem kapcsolta be, vagy nincs találat). Az első kérésnél a szerver letölti (pár mp).
  Future<ArtistInfo?> artistInfo(int id) async {
    try {
      return ArtistInfo.fromJson(await _json('GET', '/api/artists/$id/info'));
    } on ApiException catch (e) {
      if (e.status == 404 && e.code == 'no_artist_info') return null;
      rethrow;
    }
  }

  /// A videoklipek és koncertek (előadó és év szerint).
  Future<List<Video>> videos() async => [for (final v in await _jsonList('/api/videos')) Video.fromJson(v as Json)];

  /// Egy videó a fejezeteivel.
  Future<VideoDetails> video(int id) async => VideoDetails.fromJson(await _json('GET', '/api/videos/$id'));

  /// Hasonló előadók a zenetárból (az elemzés hangzása alapján).
  Future<List<ArtistSummary>> similarArtists(int id, {int? limit}) async =>
      [for (final a in await _jsonList('/api/artists/$id/similar', query: {'limit': limit})) ArtistSummary.fromJson(a as Json)];

  /// Az előadó legnépszerűbb számai ezen a szerveren (lejátszások, aztán kedvencek szerint).
  Future<List<Track>> artistTopTracks(int id, {int? limit}) async =>
      [for (final t in await _jsonList('/api/artists/$id/top', query: {'limit': limit})) Track.fromJson(t as Json)];

  /// A [by] oszlop szerinti rendezés (`title`, `album`, `bpm`, `key`, `loudness`, `format`,
  /// `duration`), [desc]: csökkenő; ha meg van adva, a [sort] helyett ez számít.
  Future<Page<Track>> tracks(
      {String? q, Quality? quality, int? artistId, String? sort, String? by, bool desc = false, int limit = 50, int offset = 0}) async {
    final j = await _json('GET', '/api/tracks', query: {
      'q': q,
      'quality': quality?.name,
      'artistId': artistId,
      'sort': sort,
      'by': by,
      if (by != null) 'desc': desc,
      'limit': limit,
      'offset': offset,
    });
    return Page([for (final t in j['items'] as List) Track.fromJson(t as Json)], (j['total'] as num).toInt());
  }

  Future<Track> track(int id) async => Track.fromJson(await _json('GET', '/api/tracks/$id'));

  /// A szám dalszövege; `null`, ha nincs (a szerver `.lrc` fájlból, címkéből, vagy ha az admin
  /// engedélyezte, az LRCLIB-ről adja).
  Future<Lyrics?> lyrics(int trackId) async {
    try {
      return Lyrics.fromJson(await _json('GET', '/api/tracks/$trackId/lyrics'));
    } on ApiException catch (e) {
      if (e.status == 404 && e.code == 'no_lyrics') return null;
      rethrow;
    }
  }

  /// A szám hullámformája az idősávhoz (0–255 közötti sávmagasságok); `null`, ha a szerveren
  /// nincs ffmpeg (`waveform_unavailable`).
  Future<List<int>?> waveform(int trackId) async {
    try {
      final j = await _json('GET', '/api/tracks/$trackId/waveform');
      return [for (final v in j['peaks'] as List) (v as num).toInt()];
    } on ApiException catch (e) {
      if (e.status == 503 && e.code == 'waveform_unavailable') return null;
      rethrow;
    }
  }

  Future<List<ArtistLetter>> artistLetters() async => [for (final l in await _jsonList('/api/artists/letters')) ArtistLetter.fromJson(l as Json)];

  /// Egy mappa tartalma; [path] nélkül a figyelt mappák.
  Future<BrowseResult> browse({String? path}) async => BrowseResult.fromJson(await _json('GET', '/api/browse', query: {'path': path}));

  /// Egy mappa és az almappáinak összes száma (a mappa lejátszásához), fájlnév szerint.
  Future<List<Track>> folderTracks(String path) async =>
      [for (final t in await _jsonList('/api/browse/tracks', query: {'path': path})) Track.fromJson(t as Json)];

  Future<SearchResult> search(String q, {int? limit}) async => SearchResult.fromJson(await _json('GET', '/api/search', query: {'q': q, 'limit': limit}));

  // Kedvencek, előzmények, listák

  Future<FavoriteIds> favorites() async => FavoriteIds.fromJson(await _json('GET', '/api/favorites'));
  Future<void> setFavoriteTrack(int id, bool favorite) => _empty(favorite ? 'PUT' : 'DELETE', '/api/favorites/tracks/$id');
  Future<void> setFavoriteAlbum(int id, bool favorite) => _empty(favorite ? 'PUT' : 'DELETE', '/api/favorites/albums/$id');

  Future<void> reportPlay(int trackId, {int? playedMs}) => _empty('POST', '/api/plays', body: {'trackId': trackId, 'playedMs': playedMs});

  Future<Page<Track>> favoriteTracks({int limit = 500, int offset = 0}) async {
    final j = await _json('GET', '/api/favorites/tracks', query: {'limit': limit, 'offset': offset});
    return Page([for (final t in j['items'] as List) Track.fromJson(t as Json)], (j['total'] as num).toInt());
  }

  /// A saját listák; [containsTrack] megadva mindegyiknél jelzi, rajta van-e az a szám.
  Future<List<PlaylistSummary>> playlists({int? containsTrack}) async =>
      [for (final p in await _jsonList('/api/playlists', query: {'containsTrack': containsTrack})) PlaylistSummary.fromJson(p as Json)];

  Future<PlaylistDetail> playlist(int id) async => PlaylistDetail.fromJson(await _json('GET', '/api/playlists/$id'));

  /// Új lista. Foglalt névnél [ApiException] 409-cel.
  Future<PlaylistSummary> createPlaylist(String name, {String? description, List<int> trackIds = const []}) async =>
      PlaylistSummary.fromJson(await _json('POST', '/api/playlists', body: {'name': name, 'description': description, 'trackIds': trackIds}));

  Future<PlaylistSummary> renamePlaylist(int id, String name) async =>
      PlaylistSummary.fromJson(await _json('PATCH', '/api/playlists/$id', body: {'name': name}));

  Future<void> deletePlaylist(int id) => _empty('DELETE', '/api/playlists/$id');

  /// Számok a listára: a végére, vagy a [position]-adik helyre.
  Future<PlaylistSummary> addToPlaylist(int id, List<int> trackIds, {int? position}) async =>
      PlaylistSummary.fromJson(await _json('POST', '/api/playlists/$id/items', body: {'trackIds': trackIds, 'position': position}));

  Future<void> removeFromPlaylist(int id, int itemId) => _empty('DELETE', '/api/playlists/$id/items/$itemId');

  Future<void> movePlaylistItem(int id, int itemId, int position) =>
      _empty('POST', '/api/playlists/$id/items/$itemId/move', body: {'position': position});

  // Ajánló ------------------------------------------------------------------------------------

  /// A felfedezés oldal.
  Future<Discover> discover({int? limit}) async => Discover.fromJson(await _json('GET', '/api/discover', query: {'limit': limit}));

  /// Egy napi mix számai.
  Future<MixDetail> dailyMix(Mood mood) async => MixDetail.fromJson(await _json('GET', '/api/mixes/${mood.key}'));

  /// Hangulat és tempó szerinti mix.
  Future<List<Suggestion>> moodMix(Mood mood, {double? bpmMin, double? bpmMax, int? limit}) async =>
      _suggestionList(await _json('POST', '/api/mixes', body: {'mood': mood.key, 'bpmMin': bpmMin, 'bpmMax': bpmMax, 'limit': limit}));

  /// Végtelen rádió egy számból, albumból vagy előadóból; az első elem a kiindulás.
  Future<List<Suggestion>> radio({int? trackId, int? albumId, int? artistId, List<int> exclude = const [], int? limit}) async => _suggestionList(
      await _json('POST', '/api/radio', body: {'trackId': trackId, 'albumId': albumId, 'artistId': artistId, 'exclude': exclude, 'limit': limit}));

  /// Automatikus folytatás: hasonló számok a sor végére.
  Future<List<Suggestion>> continueQueue(List<int> recent, {List<int> exclude = const [], int? limit}) async =>
      _suggestionList(await _json('POST', '/api/recommendations/continue', body: {'recent': recent, 'exclude': exclude, 'limit': limit}));

  /// A számhoz leginkább hasonlók.
  Future<List<Suggestion>> similarTracks(int id, {int? limit}) async => _suggestionList(await _json('GET', '/api/tracks/$id/similar', query: {'limit': limit}));

  /// Automix: az átmenetek a sor egymást követő számai között (a lejátszás sorrendjében).
  Future<AutomixPlan> automixPlan(List<int> tracks, {double? length}) async =>
      AutomixPlan.fromJson(await _json('POST', '/api/automix/plan', body: {'tracks': tracks, 'length': length}));

  /// A saját eszközeim a Connect listában, és be van-e kapcsolva a Connect.
  Future<ConnectDevices> connectDevices() async => ConnectDevices.fromJson(await _json('GET', '/api/connect/devices'));

  /// Parancs egy csatlakozott eszköznek.
  Future<void> connectCommand(int device, ConnectCommand command) =>
      _empty('POST', '/api/connect/devices/$device/command', body: command.toJson());

  /// A Connect WebSocket-kapcsolata (csak bejelentkezve).
  Future<ConnectChannel> openConnect({String? userAgent}) => WebSocketConnectChannel.open(baseUrl, token ?? '', userAgent: userAgent);

  /// Az elején átugrott javaslat (enyhe negatív jel).
  Future<void> reportSkip(int trackId) => _empty('POST', '/api/recommendations/feedback', body: {'trackId': trackId, 'kind': 'skip'});

  /// „Ne javasold” (vagy visszavonása).
  Future<void> setHidden(int trackId, bool hidden) => hidden
      ? _empty('POST', '/api/recommendations/feedback', body: {'trackId': trackId, 'kind': 'hide'})
      : _empty('DELETE', '/api/recommendations/feedback/$trackId');

  static List<Suggestion> _suggestionList(Json j) => [for (final s in j['tracks'] as List? ?? const []) Suggestion.fromJson(s as Json)];
}
