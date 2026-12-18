// A szerver válaszainak modelljei (az `api/openapi.json` sémái alapján, kézzel).

typedef Json = Map<String, dynamic>;

int? _int(Object? v) => v is num ? v.toInt() : null;
DateTime? _date(Object? v) => v is String ? DateTime.tryParse(v) : null;
List<T> _list<T>(Object? v, T Function(Json) f) => v is List ? [for (final e in v) f(e as Json)] : <T>[];

/// Minőségi osztály: `dsd`, `hires`, `cd` (később `lossy`).
enum Quality {
  dsd,
  hires,
  cd,
  lossy,

  /// Csak szűrő (`quality=mqa`): az MQA-albumok és -számok, minőségtől függetlenül. Egy album
  /// vagy szám minősége sosem ez; azt az `mqa` mezője jelzi.
  mqa;

  static Quality parse(String? s) => switch (s) {
        'dsd' => Quality.dsd,
        'hires' => Quality.hires,
        'cd' => Quality.cd,
        _ => Quality.lossy,
      };

  /// A szűrőkön: „DSD”, „Hi-Res”, „CD-minőség”, „Veszteséges”.
  String get label => switch (this) {
        Quality.dsd => 'DSD',
        Quality.hires => 'Hi-Res',
        Quality.cd => 'CD-minőség',
        Quality.lossy => 'Veszteséges',
        Quality.mqa => 'MQA',
      };
}

/// A kiadás típusa: album, koncertalbum, EP vagy kislemez.
enum ReleaseType {
  album,
  live,
  ep,
  single;

  static ReleaseType parse(String? s) => switch (s) {
        'live' => ReleaseType.live,
        'ep' => ReleaseType.ep,
        'single' => ReleaseType.single,
        _ => ReleaseType.album,
      };

  /// Az album fejlécén: „Album”, „Koncertalbum”, „EP”, „Kislemez”.
  String get label => switch (this) {
        ReleaseType.album => 'Album',
        ReleaseType.live => 'Koncertalbum',
        ReleaseType.ep => 'EP',
        ReleaseType.single => 'Kislemez',
      };

  /// A csoport, ahova az előadó oldalán és a szűrőben kerül.
  ReleaseGroup get group => switch (this) {
        ReleaseType.album => ReleaseGroup.albums,
        ReleaseType.live => ReleaseGroup.live,
        ReleaseType.ep || ReleaseType.single => ReleaseGroup.eps,
      };
}

/// Az előadó oldalán a szakaszok és a szűrő: albumok, koncertalbumok, EP-k és kislemezek.
enum ReleaseGroup {
  albums,
  live,
  eps;

  String get title => switch (this) {
        ReleaseGroup.albums => 'Albumok',
        ReleaseGroup.live => 'Koncertalbumok',
        ReleaseGroup.eps => 'EP-k és kislemezek',
      };

  /// A szerver szűrőjének értéke (`/api/albums?release=`).
  String get apiName => switch (this) {
        ReleaseGroup.albums => 'album',
        ReleaseGroup.live => 'live',
        ReleaseGroup.eps => 'ep',
      };
}

enum Role { admin, listener }

final class Health {
  const Health({required this.name, required this.version, required this.transcoding});
  factory Health.fromJson(Json j) => Health(
        name: j['name'] as String? ?? 'Vela',
        version: j['version'] as String? ?? '',
        transcoding: [for (final t in (j['transcoding'] as List? ?? const [])) t as String],
      );
  final String name;
  final String version;
  final List<String> transcoding;
}

final class User {
  const User({required this.id, required this.username, this.displayName, required this.role, required this.mustChangePassword});
  factory User.fromJson(Json j) => User(
        id: _int(j['id'])!,
        username: j['username'] as String,
        displayName: j['displayName'] as String?,
        role: j['role'] == 'admin' ? Role.admin : Role.listener,
        mustChangePassword: j['mustChangePassword'] == true,
      );
  final int id;
  final String username;
  final String? displayName;
  final Role role;
  final bool mustChangePassword;

  String get shownName => (displayName?.trim().isNotEmpty ?? false) ? displayName!.trim() : username;
}

final class Session {
  const Session({required this.id, required this.deviceName, required this.current, this.client, this.lastSeenAt});
  factory Session.fromJson(Json j) => Session(
        id: _int(j['id'])!,
        deviceName: j['deviceName'] as String? ?? '',
        current: j['current'] == true,
        client: j['client'] as String?,
        lastSeenAt: _date(j['lastSeenAt']),
      );
  final int id;
  final String deviceName;
  final bool current;
  final String? client;
  final DateTime? lastSeenAt;
}

/// Belépés (jelszóval vagy párosítással) eredménye.
final class LoginResult {
  const LoginResult({required this.user, required this.session, this.token});
  factory LoginResult.fromJson(Json j) =>
      LoginResult(user: User.fromJson(j['user'] as Json), session: Session.fromJson(j['session'] as Json), token: j['token'] as String?);
  final User user;
  final Session session;
  final String? token;
}

final class Me {
  const Me({required this.user, required this.session});
  factory Me.fromJson(Json j) => Me(user: User.fromJson(j['user'] as Json), session: Session.fromJson(j['session'] as Json));
  final User user;
  final Session session;
}

final class ArtistRef {
  const ArtistRef(this.id, this.name);
  factory ArtistRef.fromJson(Json j) => ArtistRef(_int(j['id'])!, j['name'] as String? ?? '');
  final int id;
  final String name;
}

/// A formátum adatai, ahogy a jelvényeken látszik („FLAC · 24/96”, „DSF · DSD128”).
mixin AudioFormat {
  String get format;
  Quality get quality;
  int get sampleRate;
  int? get bits;
  bool get dsd;

  /// A formátum neve a felirat elejéről (`FLAC 24/96` → `FLAC`).
  String get codecLabel => format.split(' ').first;

  /// A felbontás (`24/96`, `DSD128`, `16/44,1`).
  String get resolution {
    final parts = format.split(' ');
    return parts.length > 1 ? parts.sublist(1).join(' ') : format;
  }
}

final class AlbumSummary with AudioFormat {
  const AlbumSummary({
    required this.id,
    required this.title,
    required this.artist,
    this.year,
    this.genre,
    this.cover,
    required this.format,
    required this.quality,
    required this.sampleRate,
    this.bits,
    required this.channels,
    required this.dsd,
    required this.trackCount,
    required this.durationMs,
    required this.versionCount,
    this.addedAt,
    this.releaseType = ReleaseType.album,
    this.mqa = false,
    this.explicit = false,
  });
  factory AlbumSummary.fromJson(Json j) => AlbumSummary(
        id: _int(j['id'])!,
        title: j['title'] as String? ?? '',
        artist: ArtistRef.fromJson(j['artist'] as Json),
        year: _int(j['year']),
        genre: j['genre'] as String?,
        cover: j['cover'] as String?,
        format: j['format'] as String? ?? '',
        quality: Quality.parse(j['quality'] as String?),
        sampleRate: _int(j['sampleRate']) ?? 0,
        bits: _int(j['bits']),
        channels: _int(j['channels']) ?? 2,
        dsd: j['dsd'] == true,
        trackCount: _int(j['trackCount']) ?? 0,
        durationMs: _int(j['durationMs']) ?? 0,
        versionCount: _int(j['versionCount']) ?? 1,
        addedAt: _date(j['addedAt']),
        releaseType: ReleaseType.parse(j['releaseType'] as String?),
        mqa: j['mqa'] == true,
        explicit: j['explicit'] == true,
      );
  final int id;
  final String title;
  final ArtistRef artist;
  final int? year;
  final String? genre;
  final String? cover;
  @override
  final String format;
  @override
  final Quality quality;
  @override
  final int sampleRate;
  @override
  final int? bits;
  final int channels;
  @override
  final bool dsd;
  final int trackCount;
  final int durationMs;
  final int versionCount;
  final DateTime? addedAt;
  final ReleaseType releaseType;

  /// A legjobb verzió MQA.
  final bool mqa;

  /// Van benne szókimondó (EXPLICIT) szám.
  final bool explicit;
}

final class AlbumVersion with AudioFormat {
  const AlbumVersion({
    required this.id,
    required this.format,
    required this.quality,
    required this.sampleRate,
    this.bits,
    required this.dsd,
    required this.trackCount,
    required this.durationMs,
    required this.totalBytes,
    this.cover,
    this.year,
    this.label,
    this.codec = '',
    this.channels = 2,
    this.dir = '',
    this.catalogNumber,
    this.mqa = false,
    this.explicit = false,
  });
  factory AlbumVersion.fromJson(Json j) => AlbumVersion(
        id: _int(j['id'])!,
        format: j['format'] as String? ?? '',
        quality: Quality.parse(j['quality'] as String?),
        sampleRate: _int(j['sampleRate']) ?? 0,
        bits: _int(j['bits']),
        dsd: j['dsd'] == true,
        trackCount: _int(j['trackCount']) ?? 0,
        durationMs: _int(j['durationMs']) ?? 0,
        totalBytes: _int(j['totalBytes']) ?? 0,
        cover: j['cover'] as String?,
        year: _int(j['year']),
        label: j['label'] as String?,
        codec: j['codec'] as String? ?? '',
        channels: _int(j['channels']) ?? 2,
        dir: j['dir'] as String? ?? '',
        catalogNumber: j['catalogNumber'] as String?,
        mqa: j['mqa'] == true,
        explicit: j['explicit'] == true,
      );
  final int id;
  @override
  final String format;
  @override
  final Quality quality;
  @override
  final int sampleRate;
  @override
  final int? bits;
  @override
  final bool dsd;
  final int trackCount;
  final int durationMs;
  final int totalBytes;
  final String? cover;
  final int? year;
  final String? label;
  final String codec;
  final int channels;

  /// A verzió mappája a szerveren.
  final String dir;
  final String? catalogNumber;
  final bool mqa;
  final bool explicit;
}

final class Track with AudioFormat {
  const Track({
    required this.id,
    required this.title,
    this.artist,
    this.artistId,
    this.trackNo,
    this.discNo,
    this.year,
    this.durationMs,
    required this.format,
    required this.quality,
    required this.codec,
    required this.sampleRate,
    this.bits,
    required this.channels,
    required this.dsd,
    required this.fileSize,
    required this.fileName,
    required this.albumId,
    required this.versionId,
    required this.albumTitle,
    required this.albumArtist,
    this.cover,
    this.mqa = false,
    this.mqaOriginalRate,
    this.explicit = false,
    this.bpm,
    this.keyTonic,
    this.keyScale,
    this.camelot,
    this.loudness,
  });
  factory Track.fromJson(Json j) => Track(
        id: _int(j['id'])!,
        title: j['title'] as String? ?? '',
        artist: j['artist'] as String?,
        artistId: _int(j['artistId']),
        trackNo: _int(j['trackNo']),
        discNo: _int(j['discNo']),
        year: _int(j['year']),
        durationMs: _int(j['durationMs']),
        format: j['format'] as String? ?? '',
        quality: Quality.parse(j['quality'] as String?),
        codec: j['codec'] as String? ?? '',
        sampleRate: _int(j['sampleRate']) ?? 0,
        bits: _int(j['bits']),
        channels: _int(j['channels']) ?? 2,
        dsd: j['dsd'] == true,
        fileSize: _int(j['fileSize']) ?? 0,
        fileName: j['fileName'] as String? ?? '',
        albumId: _int(j['albumId']) ?? 0,
        versionId: _int(j['versionId']) ?? 0,
        albumTitle: j['albumTitle'] as String? ?? '',
        albumArtist: j['albumArtist'] as String? ?? '',
        cover: j['cover'] as String?,
        mqa: j['mqa'] == true,
        mqaOriginalRate: _int(j['mqaOriginalRate']),
        explicit: j['explicit'] == true,
        bpm: (j['bpm'] as num?)?.toDouble(),
        keyTonic: j['keyTonic'] as String?,
        keyScale: j['keyScale'] as String?,
        camelot: j['camelot'] as String?,
        loudness: (j['loudness'] as num?)?.toDouble(),
      );
  final int id;
  final String title;
  final String? artist;
  final int? artistId;
  final int? trackNo;
  final int? discNo;
  final int? year;
  final int? durationMs;
  @override
  final String format;
  @override
  final Quality quality;
  final String codec;
  @override
  final int sampleRate;
  @override
  final int? bits;
  final int channels;
  @override
  final bool dsd;
  final int fileSize;
  final String fileName;
  final int albumId;
  final int versionId;
  final String albumTitle;
  final String albumArtist;
  final String? cover;

  /// MQA-fájl (a DAC bontja ki, ha bit-perfect kapja).
  final bool mqa;

  /// Az MQA eredeti (stúdió) mintavétele Hz-ben, ha a fájl megadja.
  final int? mqaOriginalRate;

  /// Szókimondó tartalom (EXPLICIT).
  final bool explicit;

  /// Az elemzés szerinti tempó (BPM); `null`, amíg nincs elemezve.
  final double? bpm;

  /// A hangnem alaphangja angol jelöléssel („C”, „F#”, „Bb”).
  final String? keyTonic;

  /// `major` vagy `minor`.
  final String? keyScale;

  /// A hangnem Camelot-kódja („8A”).
  final String? camelot;

  /// Az integrált hangosság (LUFS, a hallott hangerő decibelben).
  final double? loudness;

  /// A hangnem magyarul: „e-moll”, „Fisz-dúr”, „B-dúr”; `null`, ha nincs elemezve.
  String? get keyName {
    final t = keyTonic;
    if (t == null || t.isEmpty) return null;
    final name = hungarianNote(t);
    return keyScale == 'minor' ? '${name.toLowerCase()}-moll' : '$name-dúr';
  }

  /// A szám előadója, ha nincs, az albumé.
  String get shownArtist => (artist?.trim().isNotEmpty ?? false) ? artist!.trim() : albumArtist;
  Duration? get duration => durationMs == null ? null : Duration(milliseconds: durationMs!);
}

final class Page<T> {
  const Page(this.items, this.total);
  final List<T> items;
  final int total;
}

final class AlbumDetail {
  const AlbumDetail({required this.album, required this.versions, required this.versionId, required this.tracks});
  factory AlbumDetail.fromJson(Json j) => AlbumDetail(
        album: AlbumSummary.fromJson(j['album'] as Json),
        versions: _list(j['versions'], AlbumVersion.fromJson),
        versionId: _int(j['versionId'])!,
        tracks: _list(j['tracks'], Track.fromJson),
      );
  final AlbumSummary album;
  final List<AlbumVersion> versions;

  /// Ennek a verziónak a számai jöttek.
  final int versionId;
  final List<Track> tracks;

  AlbumVersion? get version => versions.where((v) => v.id == versionId).firstOrNull;
}

final class ArtistSummary {
  const ArtistSummary({required this.id, required this.name, required this.albumCount, required this.trackCount, this.cover, this.bestQuality});
  factory ArtistSummary.fromJson(Json j) => ArtistSummary(
        id: _int(j['id'])!,
        name: j['name'] as String? ?? '',
        albumCount: _int(j['albumCount']) ?? 0,
        trackCount: _int(j['trackCount']) ?? 0,
        cover: j['cover'] as String?,
        bestQuality: j['bestQuality'] == null ? null : Quality.parse(j['bestQuality'] as String),
      );
  final int id;
  final String name;
  final int albumCount;
  final int trackCount;
  final String? cover;
  final Quality? bestQuality;
}

final class ArtistDetail {
  const ArtistDetail({required this.artist, required this.albums, required this.appearsOn});
  factory ArtistDetail.fromJson(Json j) => ArtistDetail(
        artist: ArtistSummary.fromJson(j['artist'] as Json),
        albums: _list(j['albums'], AlbumSummary.fromJson),
        appearsOn: _list(j['appearsOn'], AlbumSummary.fromJson),
      );
  final ArtistSummary artist;
  final List<AlbumSummary> albums;
  final List<AlbumSummary> appearsOn;
}

/// Az előadó adatai az internetről (MusicBrainz, Wikipédia); csak ha az admin bekapcsolta.
final class ArtistInfo {
  const ArtistInfo({
    required this.musicbrainzId,
    this.kind,
    this.country,
    this.area,
    this.beginYear,
    this.endYear,
    this.genres = const [],
    this.description,
    this.descriptionLang,
    this.wikipediaUrl,
    this.image,
    this.attribution,
  });
  factory ArtistInfo.fromJson(Json j) => ArtistInfo(
        musicbrainzId: j['musicbrainzId'] as String? ?? '',
        kind: j['kind'] as String?,
        country: j['country'] as String?,
        area: j['area'] as String?,
        beginYear: _int(j['beginYear']),
        endYear: _int(j['endYear']),
        genres: [for (final g in j['genres'] as List? ?? const []) g as String],
        description: j['description'] as String?,
        descriptionLang: j['descriptionLang'] as String?,
        wikipediaUrl: j['wikipediaUrl'] as String?,
        image: j['image'] as String?,
        attribution: j['attribution'] as String?,
      );
  final String musicbrainzId;

  /// group | person | orchestra | choir | character | other
  final String? kind;

  /// ISO 3166-1 országkód (`HU`, `GB`).
  final String? country;

  /// A terület neve angolul, ha nincs országkód (pl. `Europe`).
  final String? area;

  /// Az alakulás (személynél a születés) éve.
  final int? beginYear;
  final int? endYear;
  final List<String> genres;

  /// 2–3 mondatos leírás a Wikipédiából.
  final String? description;

  /// `hu` vagy `en`.
  final String? descriptionLang;
  final String? wikipediaUrl;

  /// A Wikipédia-cikk képe (borítóazonosító, mint az albumoknál).
  final String? image;

  /// A forrásmegjelölés: „Leírás: Wikipédia (CC BY-SA)”.
  final String? attribution;
}

final class SearchResult {
  const SearchResult({required this.artists, required this.albums, required this.tracks});
  factory SearchResult.fromJson(Json j) => SearchResult(
        artists: _list(j['artists'], ArtistSummary.fromJson),
        albums: _list(j['albums'], AlbumSummary.fromJson),
        tracks: _list(j['tracks'], Track.fromJson),
      );
  final List<ArtistSummary> artists;
  final List<AlbumSummary> albums;
  final List<Track> tracks;

  bool get isEmpty => artists.isEmpty && albums.isEmpty && tracks.isEmpty;
  int get count => artists.length + albums.length + tracks.length;
}

final class ContinueListening {
  const ContinueListening({required this.album, required this.track, required this.position, this.nextTrackId});
  factory ContinueListening.fromJson(Json j) => ContinueListening(
        album: AlbumSummary.fromJson(j['album'] as Json),
        track: Track.fromJson(j['track'] as Json),
        position: _int(j['position']) ?? 1,
        nextTrackId: _int(j['nextTrackId']),
      );
  final AlbumSummary album;
  final Track track;

  /// A szám helye az albumon, 1-től.
  final int position;
  final int? nextTrackId;
}

final class Home {
  const Home({this.continueListening, required this.recentlyAdded, required this.recentlyPlayed});
  factory Home.fromJson(Json j) => Home(
        continueListening: j['continueListening'] == null ? null : ContinueListening.fromJson(j['continueListening'] as Json),
        recentlyAdded: _list(j['recentlyAdded'], AlbumSummary.fromJson),
        recentlyPlayed: _list(j['recentlyPlayed'], AlbumSummary.fromJson),
      );
  final ContinueListening? continueListening;
  final List<AlbumSummary> recentlyAdded;
  final List<AlbumSummary> recentlyPlayed;
}

final class PairRequest {
  const PairRequest({required this.code, required this.secret, required this.expiresAt});
  factory PairRequest.fromJson(Json j) =>
      PairRequest(code: j['code'] as String, secret: j['secret'] as String, expiresAt: _date(j['expiresAt']) ?? DateTime.now().add(const Duration(minutes: 2)));
  final String code;
  final String secret;
  final DateTime expiresAt;
}

/// A párosítási kérés állapota.
sealed class PairClaim {
  const PairClaim();
}

final class PairPending extends PairClaim {
  const PairPending();
}

final class PairApproved extends PairClaim {
  const PairApproved(this.login);
  final LoginResult login;
}

final class PairRejected extends PairClaim {
  const PairRejected();
}

/// Lejárt, vagy már felhasználták.
final class PairExpired extends PairClaim {
  const PairExpired();
}

final class FavoriteIds {
  const FavoriteIds({required this.tracks, required this.albums});
  factory FavoriteIds.fromJson(Json j) => FavoriteIds(
        tracks: {for (final t in (j['tracks'] as List? ?? const [])) _int(t)!},
        albums: {for (final a in (j['albums'] as List? ?? const [])) _int(a)!},
      );
  final Set<int> tracks;
  final Set<int> albums;
}

final class PlaylistSummary {
  const PlaylistSummary({required this.id, required this.name, this.description, required this.trackCount, required this.durationMs, required this.covers, this.containsTrack, this.updatedAt});
  factory PlaylistSummary.fromJson(Json j) => PlaylistSummary(
        id: _int(j['id'])!,
        name: j['name'] as String? ?? '',
        description: j['description'] as String?,
        trackCount: _int(j['trackCount']) ?? 0,
        durationMs: _int(j['durationMs']) ?? 0,
        covers: [for (final c in (j['covers'] as List? ?? const [])) c as String],
        containsTrack: j['containsTrack'] as bool?,
        updatedAt: _date(j['updatedAt']),
      );
  final int id;
  final String name;
  final String? description;
  final int trackCount;
  final int durationMs;
  final List<String> covers;
  final bool? containsTrack;

  /// Mikor módosult utoljára (rendezéshez).
  final DateTime? updatedAt;
}

/// Egy szám egy listán (ugyanaz a szám többször is szerepelhet, ezért külön azonosítója van).
final class PlaylistItem {
  const PlaylistItem({required this.itemId, required this.track, this.addedAt});
  factory PlaylistItem.fromJson(Json j) =>
      PlaylistItem(itemId: _int(j['itemId'])!, track: Track.fromJson(j['track'] as Json), addedAt: _date(j['addedAt']));
  final int itemId;
  final Track track;
  final DateTime? addedAt;
}

final class PlaylistDetail {
  const PlaylistDetail({required this.playlist, required this.items});
  factory PlaylistDetail.fromJson(Json j) =>
      PlaylistDetail(playlist: PlaylistSummary.fromJson(j['playlist'] as Json), items: _list(j['items'], PlaylistItem.fromJson));
  final PlaylistSummary playlist;
  final List<PlaylistItem> items;
}

/// Egy mappa a szerveren (a Mappák nézethez).
final class FolderEntry {
  const FolderEntry({required this.name, required this.path, required this.trackCount, required this.totalBytes, this.format, this.quality, this.cover});
  factory FolderEntry.fromJson(Json j) => FolderEntry(
        name: j['name'] as String? ?? '',
        path: j['path'] as String? ?? '',
        trackCount: _int(j['trackCount']) ?? 0,
        totalBytes: _int(j['totalBytes']) ?? 0,
        format: j['format'] as String?,
        quality: j['quality'] == null ? null : Quality.parse(j['quality'] as String),
        cover: j['cover'] as String?,
      );
  final String name;
  final String path;

  /// A számok száma a mappában és az almappáiban.
  final int trackCount;
  final int totalBytes;

  /// A legjobb minőségű szám formátuma, pl. „DSD128”, „FLAC 24/96”.
  final String? format;
  final Quality? quality;
  final String? cover;
}

final class FolderCrumb {
  const FolderCrumb(this.name, this.path);
  factory FolderCrumb.fromJson(Json j) => FolderCrumb(j['name'] as String? ?? '', j['path'] as String? ?? '');
  final String name;
  final String path;
}

/// Egy mappa tartalma; a [path] nélküli a figyelt mappák listája.
final class BrowseResult {
  const BrowseResult({this.path, this.parent, this.root, required this.breadcrumbs, required this.folders, required this.tracks});
  factory BrowseResult.fromJson(Json j) => BrowseResult(
        path: j['path'] as String?,
        parent: j['parent'] as String?,
        root: j['root'] as String?,
        breadcrumbs: _list(j['breadcrumbs'], FolderCrumb.fromJson),
        folders: _list(j['folders'], FolderEntry.fromJson),
        tracks: _list(j['tracks'], Track.fromJson),
      );
  final String? path;

  /// A szülőmappa; a figyelt mappánál nincs (onnan a figyelt mappák listája jön).
  final String? parent;
  final String? root;
  final List<FolderCrumb> breadcrumbs;
  final List<FolderEntry> folders;

  /// A közvetlenül ebben a mappában lévő számok, fájlnév szerint.
  final List<Track> tracks;
}

/// Egy kezdőbetű az előadók név szerinti listájában (a betű szerinti ugráshoz).
final class ArtistLetter {
  const ArtistLetter({required this.letter, required this.count, required this.offset});
  factory ArtistLetter.fromJson(Json j) =>
      ArtistLetter(letter: j['letter'] as String? ?? '#', count: _int(j['count']) ?? 0, offset: _int(j['offset']) ?? 0);
  final String letter;
  final int count;

  /// Az első ilyen betűs előadó helye a név szerinti listában.
  final int offset;
}

final class LibraryStats {
  const LibraryStats({required this.artists, required this.albums, required this.tracks, required this.totalBytes});
  factory LibraryStats.fromJson(Json j) => LibraryStats(
        artists: _int(j['artists']) ?? 0,
        albums: _int(j['albums']) ?? 0,
        tracks: _int(j['tracks']) ?? 0,
        totalBytes: _int(j['totalBytes']) ?? 0,
      );
  final int artists;
  final int albums;
  final int tracks;
  final int totalBytes;
}

final class ServerInfo {
  const ServerInfo({required this.name, required this.version, required this.library, required this.transcoding});
  factory ServerInfo.fromJson(Json j) => ServerInfo(
        name: j['name'] as String? ?? 'Vela',
        version: j['version'] as String? ?? '',
        library: LibraryStats.fromJson(j['library'] as Json? ?? const {}),
        transcoding: [for (final t in (j['transcoding'] as List? ?? const [])) t as String],
      );
  final String name;
  final String version;
  final LibraryStats library;
  final List<String> transcoding;
}

/// Egy kiadott párosítási kód (6 számjegy).
final class PairCode {
  const PairCode({required this.code, required this.expiresAt});
  factory PairCode.fromJson(Json j) =>
      PairCode(code: j['code'] as String, expiresAt: _date(j['expiresAt']) ?? DateTime.now().add(const Duration(minutes: 2)));
  final String code;
  final DateTime expiresAt;
}

/// Egy kiadott kód állapota: ha belépett vele egy eszköz, a neve.
final class PairGrantStatus {
  const PairGrantStatus({required this.used, this.deviceName});
  factory PairGrantStatus.fromJson(Json j) => PairGrantStatus(used: j['status'] == 'used', deviceName: j['deviceName'] as String?);
  final bool used;
  final String? deviceName;
}

/// Egy másik eszköz párosítási kérése (jóváhagyás előtt).
final class PairRequestInfo {
  const PairRequestInfo({required this.deviceName, this.client});
  factory PairRequestInfo.fromJson(Json j) => PairRequestInfo(deviceName: j['deviceName'] as String? ?? '', client: j['client'] as String?);
  final String deviceName;
  final String? client;
}

/// A párosítási kód szövege tagolva: `482913` → `482 913`.
String formatPairCode(String code) => code.length == 6 ? '${code.substring(0, 3)} ${code.substring(3)}' : code;

/// A dalszöveg forrása.
enum LyricsSource {
  /// `.lrc` fájl a szám mellett.
  file,

  /// A hangfájl címkéjében.
  embedded,

  /// Az LRCLIB online adatbázisából.
  lrclib;

  static LyricsSource parse(String? s) => values.where((v) => v.name == s).firstOrNull ?? file;
}

/// A dalszöveg egy sora; [ms]: a kezdete (csak időzített szövegnél).
final class LyricLine {
  const LyricLine(this.text, {this.ms});
  final String text;
  final int? ms;

  factory LyricLine.fromJson(Json j) => LyricLine(j['text'] as String? ?? '', ms: _int(j['ms']));
}

/// Egy szám dalszövege.
final class Lyrics {
  const Lyrics({required this.source, required this.synced, this.instrumental = false, required this.lines});
  final LyricsSource source;

  /// Időzített (szinkronizált): minden sornak van kezdőideje.
  final bool synced;

  /// Instrumentális szám: nincs szövege.
  final bool instrumental;
  final List<LyricLine> lines;

  factory Lyrics.fromJson(Json j) => Lyrics(
        source: LyricsSource.parse(j['source'] as String?),
        synced: j['synced'] as bool? ?? false,
        instrumental: j['instrumental'] as bool? ?? false,
        lines: [for (final l in j['lines'] as List? ?? const []) LyricLine.fromJson(l as Json)],
      );
}

/// A négy hangulat: napi mixek és hangulat-mix.
enum Mood {
  calm('calm'),
  energy('energy'),
  focus('focus'),
  evening('evening');

  const Mood(this.key);
  final String key;

  static Mood? parse(String? s) => values.where((m) => m.key == s).firstOrNull;
}

/// Egy javasolt szám és hogy miért: `seed`, `tempo`, `key`, `mood:calm`, `favorite`, `often`,
/// `rare`, `similar`.
final class Suggestion {
  const Suggestion({required this.track, this.reasons = const [], this.bpm, this.camelot});
  final Track track;
  final List<String> reasons;
  final double? bpm;
  final String? camelot;

  factory Suggestion.fromJson(Json j) => Suggestion(
        track: Track.fromJson(j['track'] as Json),
        reasons: [for (final r in j['reasons'] as List? ?? const []) r as String],
        bpm: (j['bpm'] as num?)?.toDouble(),
        camelot: j['camelot'] as String?,
      );
}

List<Suggestion> _suggestions(Json j) => _list(j['tracks'], Suggestion.fromJson);

/// Egy napi mix a felfedezés oldalon.
final class MixSummary {
  const MixSummary({required this.mood, required this.name, this.artists = const [], required this.trackCount, this.covers = const []});
  final Mood mood;
  final String name;
  final List<String> artists;
  final int trackCount;

  /// Az első albumok borítói (legfeljebb 4) a borítómozaikhoz.
  final List<String> covers;

  factory MixSummary.fromJson(Json j) => MixSummary(
        mood: Mood.parse(j['mood'] as String?) ?? Mood.calm,
        name: j['name'] as String? ?? '',
        artists: [for (final a in j['artists'] as List? ?? const []) a as String],
        trackCount: _int(j['trackCount']) ?? 0,
        covers: [for (final c in j['covers'] as List? ?? const []) c as String],
      );
}

/// A felfedezés oldal: napi mixek, „Mert sokat hallgattad…”, ritkán hallgatott kincsek.
final class Discover {
  const Discover({required this.analyzed, required this.tracks, this.mixes = const [], this.becauseAlbum, this.because = const [], this.rare = const []});
  final int analyzed;
  final int tracks;
  final List<MixSummary> mixes;
  final AlbumSummary? becauseAlbum;
  final List<AlbumSummary> because;
  final List<AlbumSummary> rare;

  factory Discover.fromJson(Json j) {
    final b = j['because'] as Json?;
    return Discover(
      analyzed: _int(j['analyzed']) ?? 0,
      tracks: _int(j['tracks']) ?? 0,
      mixes: _list(j['mixes'], MixSummary.fromJson),
      becauseAlbum: b == null ? null : AlbumSummary.fromJson(b['album'] as Json),
      because: b == null ? const [] : _list(b['albums'], AlbumSummary.fromJson),
      rare: _list(j['rare'], AlbumSummary.fromJson),
    );
  }
}

/// Egy napi mix számai.
final class MixDetail {
  const MixDetail({required this.mood, required this.name, required this.tracks});
  final Mood mood;
  final String name;
  final List<Suggestion> tracks;

  factory MixDetail.fromJson(Json j) =>
      MixDetail(mood: Mood.parse(j['mood'] as String?) ?? Mood.calm, name: j['name'] as String? ?? '', tracks: _suggestions(j));
}

/// Milyen váltás jön két szám között (Automix).
enum TransitionKind {
  /// Automix-átmenet.
  mix,

  /// Rövid átúsztatás (ütköző hangnemek).
  short,

  /// Nincs átmenet: egy album egymást követő számai (az album eredeti átmenetei szólnak).
  album,

  /// Nincs átmenet: a két szám nem mehet ugyanazon a kimeneten (DSD, eltérő mintavétel),
  /// a váltás bit-perfect és hézagmentes marad.
  format,

  /// Nincs átmenet (ismeretlen hossz, vagy túl rövid számok).
  none;

  static TransitionKind parse(String? s) => values.firstWhere((v) => v.name == s, orElse: () => none);

  /// Keverés lesz-e.
  bool get mixes => this == mix || this == short;
}

/// Az átmenet két szám között.
final class AutomixStep {
  const AutomixStep({
    required this.from,
    required this.to,
    required this.kind,
    this.outAt,
    this.inAt,
    this.length,
    this.fromBpm,
    this.toBpm,
    this.fromKey,
    this.toKey,
    this.syncBpm,
  });
  final int from;
  final int to;
  final TransitionKind kind;

  /// Az átmenet kezdete a kimenő számban, a bejövő kezdőpontja és a hossz (mp).
  final double? outAt;
  final double? inAt;
  final double? length;
  final double? fromBpm;
  final double? toBpm;
  final String? fromKey;
  final String? toKey;

  /// Tempóillesztésnél a bejövő tempója a kimenőéhez mérve (felezve vagy duplázva).
  final double? syncBpm;

  factory AutomixStep.fromJson(Json j) => AutomixStep(
        from: _int(j['from'])!,
        to: _int(j['to'])!,
        kind: TransitionKind.parse(j['kind'] as String?),
        outAt: (j['outAt'] as num?)?.toDouble(),
        inAt: (j['inAt'] as num?)?.toDouble(),
        length: (j['length'] as num?)?.toDouble(),
        fromBpm: (j['fromBpm'] as num?)?.toDouble(),
        toBpm: (j['toBpm'] as num?)?.toDouble(),
        fromKey: j['fromKey'] as String?,
        toKey: j['toKey'] as String?,
        syncBpm: (j['syncBpm'] as num?)?.toDouble(),
      );
}

/// Az átmenetek a sorhoz, és a szerver Automix-beállításai.
final class AutomixPlan {
  const AutomixPlan({required this.tempoMatch, required this.keyMatch, required this.skipAlbums, required this.length, required this.steps});
  final bool tempoMatch;
  final bool keyMatch;
  final bool skipAlbums;
  final double length;
  final List<AutomixStep> steps;

  factory AutomixPlan.fromJson(Json j) => AutomixPlan(
        tempoMatch: j['tempoMatch'] as bool? ?? true,
        keyMatch: j['keyMatch'] as bool? ?? true,
        skipAlbums: j['skipAlbums'] as bool? ?? true,
        length: (j['length'] as num?)?.toDouble() ?? 8,
        steps: [for (final t in (j['transitions'] as List? ?? const [])) AutomixStep.fromJson(t as Json)],
      );
}

/// Egy hang neve a magyar jelöléssel: B → H, Bb/A# → B, F# → Fisz, Eb → Esz.
String hungarianNote(String english) {
  const names = {
    'B': 'H', 'Bb': 'B', 'A#': 'B', 'Eb': 'Esz', 'D#': 'Disz', 'Ab': 'Asz', 'G#': 'Gisz', //
    'Db': 'Desz', 'C#': 'Cisz', 'Gb': 'Gesz', 'F#': 'Fisz',
  };
  return names[english] ?? english;
}

/// Egy videoklip vagy koncertfelvétel.
final class Video {
  const Video({
    required this.id,
    required this.title,
    this.artist,
    this.artistId,
    this.year,
    required this.kind,
    required this.durationMs,
    required this.container,
    this.videoCodec,
    this.width,
    this.height,
    this.fps,
    this.hdr,
    this.audioCodec,
    this.audioRate,
    this.audioBits,
    this.audioChannels,
    this.poster,
    required this.audioReady,
    required this.fileSize,
    required this.chapterCount,
  });
  factory Video.fromJson(Json j) => Video(
        id: _int(j['id'])!,
        title: j['title'] as String? ?? '',
        artist: j['artist'] as String?,
        artistId: _int(j['artistId']),
        year: _int(j['year']),
        kind: j['kind'] as String? ?? 'klip',
        durationMs: _int(j['durationMs']) ?? 0,
        container: j['container'] as String? ?? '',
        videoCodec: j['videoCodec'] as String?,
        width: _int(j['width']),
        height: _int(j['height']),
        fps: (j['fps'] as num?)?.toDouble(),
        hdr: j['hdr'] as String?,
        audioCodec: j['audioCodec'] as String?,
        audioRate: _int(j['audioRate']),
        audioBits: _int(j['audioBits']),
        audioChannels: _int(j['audioChannels']),
        poster: j['poster'] as String?,
        audioReady: j['audioReady'] as bool? ?? false,
        fileSize: _int(j['fileSize']) ?? 0,
        chapterCount: _int(j['chapterCount']) ?? 0,
      );
  final int id;
  final String title;
  final String? artist;
  final int? artistId;
  final int? year;

  /// `klip` vagy `koncert`.
  final String kind;
  final int durationMs;
  final String container;
  final String? videoCodec;
  final int? width;
  final int? height;
  final double? fps;

  /// `hdr10`, `hlg`, `dolby-vision`; null = SDR.
  final String? hdr;
  final String? audioCodec;
  final int? audioRate;
  final int? audioBits;
  final int? audioChannels;
  final String? poster;

  /// A hangsáv kivonata kész: a motor lejátszhatja.
  final bool audioReady;
  final int fileSize;
  final int chapterCount;

  bool get isConcert => kind == 'koncert';
  Duration get duration => Duration(milliseconds: durationMs);

  /// HEVC (H.265): Windowson ehhez a Microsoft HEVC-bővítménye kell.
  bool get isHevc => const {'hevc', 'h265'}.contains(videoCodec?.toLowerCase());

  /// A kép felbontása röviden: `4K`, `1080p`, `720p`, `480p`.
  String? get resolution {
    final h = height, w = width;
    if (h == null || w == null) return null;
    if (w >= 3200 || h >= 2000) return '4K';
    if (w >= 2400 || h >= 1400) return '1440p';
    if (w >= 1800 || h >= 1000) return '1080p';
    if (w >= 1200 || h >= 700) return '720p';
    return '${h}p';
  }

  /// `HDR10`, `HLG`, `Dolby Vision` vagy `SDR`.
  String get dynamicRange => switch (hdr) {
        null => 'SDR',
        'hdr10' => 'HDR10',
        'hlg' => 'HLG',
        'dolby-vision' => 'Dolby Vision',
        final other => other.toUpperCase(),
      };

  /// A videókodek olvasható neve: `H.264`, `HEVC`, `AV1`, `VP9`.
  String? get codecLabel => switch (videoCodec?.toLowerCase()) {
        null => null,
        'h264' || 'avc' || 'avc1' => 'H.264',
        'hevc' || 'h265' => 'HEVC',
        'av1' => 'AV1',
        'vp9' => 'VP9',
        'vp8' => 'VP8',
        'mpeg2video' => 'MPEG-2',
        final other => other.toUpperCase(),
      };

  /// A hangsáv röviden: `FLAC 5.1 · 24/48`, `AAC 2.0 · 48`.
  String? get audioLabel {
    final codec = audioCodec;
    if (codec == null) return null;
    final ch = switch (audioChannels) { null => null, 1 => '1.0', 2 => '2.0', 6 => '5.1', 8 => '7.1', final n => '$n ch' };
    final rate = audioRate == null ? null : _khz(audioRate!);
    final quality = rate == null ? null : (audioBits != null && audioBits! > 0 ? '$audioBits/$rate' : rate);
    return [[codec.toUpperCase(), ?ch].join(' '), ?quality].join(' · ');
  }

  static String _khz(int hz) {
    final k = hz / 1000;
    return k == k.roundToDouble() ? '${k.round()}' : k.toStringAsFixed(1);
  }
}

/// Egy koncert egy száma (fejezet).
final class VideoChapter {
  const VideoChapter({required this.startMs, required this.endMs, required this.title, this.trackId, this.trackQuality, this.trackFormat});
  factory VideoChapter.fromJson(Json j) => VideoChapter(
        startMs: _int(j['startMs']) ?? 0,
        endMs: _int(j['endMs']) ?? 0,
        title: j['title'] as String? ?? '',
        trackId: _int(j['trackId']),
        trackQuality: j['trackQuality'] == null ? null : Quality.parse(j['trackQuality'] as String),
        trackFormat: j['trackFormat'] as String?,
      );
  final int startMs;
  final int endMs;
  final String title;

  /// A zenetárbeli szám, ha megvan.
  final int? trackId;
  final Quality? trackQuality;

  /// `FLAC 24/96`.
  final String? trackFormat;

  Duration get start => Duration(milliseconds: startMs);
  Duration get end => Duration(milliseconds: endMs);
  Duration get length => Duration(milliseconds: endMs - startMs);
}

/// Egy videó a fejezeteivel.
final class VideoDetails {
  const VideoDetails({required this.video, required this.audioState, this.audioError, this.chaptersSource, required this.chapters});
  factory VideoDetails.fromJson(Json j) => VideoDetails(
        video: Video.fromJson(j),
        audioState: j['audioState'] as String? ?? 'varakozik',
        audioError: j['audioError'] as String?,
        chaptersSource: j['chaptersSource'] as String?,
        chapters: _list(j['chapters'], VideoChapter.fromJson),
      );
  final Video video;

  /// `varakozik`, `kesz` vagy `hiba`.
  final String audioState;
  final String? audioError;
  final String? chaptersSource;
  final List<VideoChapter> chapters;

  /// A fejezet indexe az adott időnél (-1, ha egyikbe sem esik).
  int chapterAt(Duration position) {
    final ms = position.inMilliseconds;
    for (var i = 0; i < chapters.length; i++) {
      if (ms >= chapters[i].startMs && ms < chapters[i].endMs) return i;
    }
    return -1;
  }
}
