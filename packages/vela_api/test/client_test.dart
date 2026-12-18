import 'dart:convert';

import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:test/test.dart';
import 'package:vela_api/vela_api.dart';

final _base = Uri.parse('http://vela.local:8080');

Map<String, Object?> _album(int id) => {
      'id': id,
      'title': 'Csendes órák',
      'artist': {'id': 3, 'name': 'Kovács Trió'},
      'year': 2019,
      'format': 'FLAC 24/96',
      'quality': 'hires',
      'sampleRate': 96000,
      'bits': 24,
      'channels': 2,
      'dsd': false,
      'trackCount': 9,
      'durationMs': 2400000,
      'versionCount': 1,
      'addedAt': '2026-12-01T10:00:00Z',
      'cover': 'abc',
    };

Map<String, Object?> _track(int id) => {
      'id': id,
      'title': 'Hajnal',
      'artist': null,
      'format': 'DSF DSD128',
      'quality': 'dsd',
      'codec': 'DSD',
      'sampleRate': 5644800,
      'channels': 2,
      'dsd': true,
      'fileSize': 1000,
      'fileName': '01.dsf',
      'albumId': 1,
      'versionId': 1,
      'albumTitle': 'Csendes órák',
      'albumArtist': 'Kovács Trió',
      'durationMs': 61000,
    };

Map<String, Object?> _login() => {
      'user': {'id': 1, 'username': 'peti', 'role': 'listener', 'mustChangePassword': false},
      'session': {'id': 7, 'deviceName': 'Nappali PC', 'current': true},
      'token': 'tok',
    };

http.Response _json(Object body, [int status = 200]) =>
    http.Response.bytes(utf8.encode(jsonEncode(body)), status, headers: {'content-type': 'application/json'});

void main() {
  test('a beírt címből szervercím lesz', () {
    expect(parseServerAddress('vela-01'), Uri.parse('http://vela-01:8080'));
    expect(parseServerAddress(' 192.168.1.20:9000 '), Uri.parse('http://192.168.1.20:9000'));
    expect(parseServerAddress('http://vela.local:8080/admin'), Uri.parse('http://vela.local:8080'));
    expect(parseServerAddress('https://zene.example'), Uri.parse('https://zene.example:443'));
    expect(parseServerAddress(''), isNull);
    expect(parseServerAddress('ftp://x'), isNull);
  });

  test('belépés: app-munkamenet, a token megmarad', () async {
    late http.Request seen;
    final c = VelaClient(_base, httpClient: MockClient((r) async {
      seen = r;
      return _json(_login());
    }));
    final r = await c.login('peti', 'titok', deviceName: 'Nappali PC');
    expect(seen.url.path, '/api/auth/login');
    expect(jsonDecode(seen.body), {'username': 'peti', 'password': 'titok', 'deviceName': 'Nappali PC', 'kind': 'app'});
    expect(r.user.shownName, 'peti');
    expect(c.token, 'tok');
  });

  test('a token minden kérésben ott van, a lekérdezésben csak a megadott mezők', () async {
    late http.Request seen;
    final c = VelaClient(_base, token: 'tok', httpClient: MockClient((r) async {
      seen = r;
      return _json({'items': [_album(1)], 'total': 41});
    }));
    final page = await c.albums(quality: Quality.hires, release: ReleaseGroup.eps, sort: 'added', limit: 20);
    expect(seen.headers['authorization'], 'Bearer tok');
    expect(seen.url.queryParameters, {'quality': 'hires', 'release': 'ep', 'sort': 'added', 'limit': '20', 'offset': '0'});
    expect(page.total, 41);
    final a = page.items.single;
    expect(a.artist.name, 'Kovács Trió');
    expect(a.codecLabel, 'FLAC');
    expect(a.resolution, '24/96');
    expect(a.quality, Quality.hires);
    expect(a.releaseType, ReleaseType.album, reason: 'régi szervernél is album');
    final ep = AlbumSummary.fromJson({..._album(2), 'releaseType': 'single'});
    expect((ep.releaseType, ep.releaseType.label, ep.releaseType.group.title), (ReleaseType.single, 'Kislemez', 'EP-k és kislemezek'));
    expect((a.mqa, a.explicit), (false, false), reason: 'régi szervernél nincs jelölés');
  });

  test('MQA és EXPLICIT: a mezők és a külön MQA-lista', () async {
    late http.Request seen;
    final c = VelaClient(_base, token: 'tok', httpClient: MockClient((r) async {
      seen = r;
      return _json({'items': [{..._album(3), 'mqa': true, 'explicit': true}], 'total': 1});
    }));
    final page = await c.albums(quality: Quality.mqa);
    expect(seen.url.queryParameters['quality'], 'mqa');
    expect((page.items.single.mqa, page.items.single.explicit), (true, true));
    final t = Track.fromJson({..._track(7), 'mqa': true, 'mqaOriginalRate': 352800, 'explicit': true});
    expect((t.mqa, t.mqaOriginalRate, t.explicit), (true, 352800, true));
    expect(Quality.parse('mqa'), Quality.lossy, reason: 'a szám minősége sosem MQA');
    expect(Quality.mqa.label, 'MQA');
  });

  test('a szerver hibája magyar üzenettel jön vissza', () async {
    final c = VelaClient(_base, httpClient: MockClient((r) async => _json({
          'error': {'code': 'invalid_credentials', 'message': 'Hibás felhasználónév vagy jelszó.'}
        }, 401)));
    await expectLater(
      c.login('peti', 'rossz', deviceName: 'PC'),
      throwsA(isA<ApiException>()
          .having((e) => e.status, 'status', 401)
          .having((e) => e.code, 'code', 'invalid_credentials')
          .having((e) => e.message, 'message', 'Hibás felhasználónév vagy jelszó.')),
    );
  });

  test('előadói adatok: a mezők, és null, ha nincs (404 no_artist_info)', () async {
    final c = VelaClient(_base, httpClient: MockClient((r) async => switch (r.url.path) {
          '/api/artists/3/info' => _json({
              'musicbrainzId': 'aaaaaaaa-1111-4111-8111-111111111111',
              'kind': 'group',
              'country': 'HU',
              'beginYear': 1998,
              'endYear': null,
              'genres': ['Jazz', 'Ambient'],
              'description': 'A Kovács Trió magyar dzsesszegyüttes.',
              'descriptionLang': 'hu',
              'wikipediaUrl': 'https://hu.wikipedia.org/wiki/Kov%C3%A1cs_Tri%C3%B3',
              'image': 'img1',
              'attribution': 'Leírás: Wikipédia (CC BY-SA) · Kép: Wikimedia Commons',
            }),
          '/api/artists/4/info' => _json({'error': {'code': 'no_artist_info', 'message': 'Ehhez az előadóhoz nincs online adat.'}}, 404),
          _ => _json({'error': {'code': 'artist_info_unavailable', 'message': 'A MusicBrainz vagy a Wikipédia most nem érhető el.'}}, 502),
        }));
    final info = (await c.artistInfo(3))!;
    expect((info.kind, info.country, info.beginYear, info.endYear), ('group', 'HU', 1998, null));
    expect(info.genres, ['Jazz', 'Ambient']);
    expect((info.description, info.descriptionLang, info.image), ('A Kovács Trió magyar dzsesszegyüttes.', 'hu', 'img1'));
    expect(info.attribution, 'Leírás: Wikipédia (CC BY-SA) · Kép: Wikimedia Commons');
    expect(await c.artistInfo(4), isNull);
    await expectLater(c.artistInfo(5), throwsA(isA<ApiException>().having((e) => e.status, 'status', 502)));
  });

  test('hálózati hiba: status 0', () async {
    final c = VelaClient(_base, httpClient: MockClient((r) async => throw http.ClientException('connection refused')));
    await expectLater(c.health(), throwsA(isA<ApiException>().having((e) => e.isNetwork, 'isNetwork', true)));
  });

  test('párosítás: várakozik, jóváhagyva, elutasítva, lejárt', () async {
    final answers = [
      _json({'status': 'pending', 'expiresAt': '2026-12-11T20:00:00Z'}, 202),
      _json(_login()),
      _json({'error': {'code': 'pairing_rejected', 'message': 'Elutasítva.'}}, 403),
      _json({'error': {'code': 'invalid_pair_code', 'message': 'Lejárt.'}}, 404),
    ];
    final c = VelaClient(_base, httpClient: MockClient((r) async {
      if (r.url.path == '/api/pair/requests') {
        return _json({'code': '482913', 'secret': 's', 'expiresAt': '2026-12-11T20:00:00Z'}, 201);
      }
      expect(jsonDecode(r.body), {'code': '482913', 'secret': 's'});
      return answers.removeAt(0);
    }));
    final req = await c.createPairRequest(deviceName: 'Nappali PC');
    expect(req.code, '482913');
    expect(await c.claimPairRequest(req), isA<PairPending>());
    expect(await c.claimPairRequest(req), isA<PairApproved>());
    expect(c.token, 'tok');
    expect(await c.claimPairRequest(req), isA<PairRejected>());
    expect(await c.claimPairRequest(req), isA<PairExpired>());
  });

  test('kezdőlap, album, keresés, kedvencek', () async {
    final c = VelaClient(_base, token: 'tok', httpClient: MockClient((r) async => switch (r.url.path) {
          '/api/home' => _json({
              'continueListening': {'album': _album(1), 'track': _track(5), 'position': 4, 'nextTrackId': 6, 'playedAt': '2026-12-11T19:00:00Z'},
              'recentlyAdded': [_album(2)],
              'recentlyPlayed': [],
            }),
          '/api/albums/1' => _json({
              'album': _album(1),
              'versionId': 10,
              'versions': [
                {..._album(10), 'codec': 'FLAC', 'totalBytes': 5, 'dir': 'x'}
              ],
              'tracks': [_track(5)],
            }),
          '/api/search' => _json({'artists': [], 'albums': [_album(1)], 'tracks': [_track(5)]}),
          '/api/favorites' => _json({'tracks': [5], 'albums': [1, 2]}),
          _ => _json({}, 404),
        }));
    final home = await c.home();
    expect(home.continueListening!.position, 4);
    expect(home.continueListening!.track.shownArtist, 'Kovács Trió');
    expect(home.recentlyAdded.single.id, 2);
    final album = await c.album(1);
    expect(album.version!.id, 10);
    expect(album.tracks.single.resolution, 'DSD128');
    final found = await c.search('csend');
    expect(found.count, 2);
    final fav = await c.favorites();
    expect(fav.albums, {1, 2});
  });

  test('listák, mappák, előadók betűi', () async {
    final requests = <http.Request>[];
    final summary = {'id': 4, 'name': 'Esti', 'trackCount': 1, 'durationMs': 61000, 'covers': ['abc'], 'createdAt': '2026-12-01T10:00:00Z', 'updatedAt': '2026-12-01T10:00:00Z'};
    final c = VelaClient(_base, token: 'tok', httpClient: MockClient((r) async {
      requests.add(r);
      return switch ((r.method, r.url.path)) {
        ('GET', '/api/playlists') => _json([{...summary, 'containsTrack': r.url.queryParameters['containsTrack'] == '5'}]),
        ('POST', '/api/playlists') => jsonDecode(r.body)['name'] == 'Foglalt'
            ? _json({'error': {'code': 'conflict', 'message': 'Ilyen nevű lista már van.'}}, 409)
            : _json(summary, 201),
        ('GET', '/api/playlists/4') => _json({'playlist': summary, 'items': [{'itemId': 9, 'addedAt': '2026-12-01T10:00:00Z', 'track': _track(5)}]}),
        ('POST', '/api/playlists/4/items') => _json(summary),
        ('POST', '/api/playlists/4/items/9/move') || ('DELETE', '/api/playlists/4/items/9') || ('DELETE', '/api/playlists/4') => http.Response('', 204),
        ('PATCH', '/api/playlists/4') => _json({...summary, 'name': 'Éjjeli'}),
        ('GET', '/api/browse') => _json({
            'path': r'E:\Zenetár\Kovács Trió',
            'parent': r'E:\Zenetár',
            'root': r'E:\Zenetár',
            'breadcrumbs': [{'name': 'Zenetár', 'path': r'E:\Zenetár'}],
            'folders': [{'name': 'Csendes órák', 'path': r'E:\Zenetár\Kovács Trió\Csendes órák', 'trackCount': 9, 'totalBytes': 900, 'format': 'FLAC 24/96', 'quality': 'hires'}],
            'tracks': [],
          }),
        ('GET', '/api/browse/tracks') => _json([_track(5)]),
        ('GET', '/api/artists/letters') => _json([{'letter': 'K', 'count': 2, 'offset': 0}]),
        ('GET', '/api/favorites/tracks') => _json({'items': [_track(5)], 'total': 1}),
        _ => _json({}, 404),
      };
    }));
    expect((await c.playlists(containsTrack: 5)).single.containsTrack, isTrue);
    expect((await c.createPlaylist('Esti', trackIds: [5])).id, 4);
    await expectLater(c.createPlaylist('Foglalt'), throwsA(isA<ApiException>().having((e) => e.status, 'status', 409)));
    final list = await c.playlist(4);
    expect((list.playlist.name, list.items.single.itemId, list.items.single.track.id), ('Esti', 9, 5));
    await c.addToPlaylist(4, [5, 6], position: 0);
    expect(jsonDecode(requests.last.body), {'trackIds': [5, 6], 'position': 0});
    await c.movePlaylistItem(4, 9, 2);
    expect(jsonDecode(requests.last.body), {'position': 2});
    await c.removeFromPlaylist(4, 9);
    expect((await c.renamePlaylist(4, 'Éjjeli')).name, 'Éjjeli');
    await c.deletePlaylist(4);

    final dir = await c.browse(path: r'E:\Zenetár\Kovács Trió');
    expect(requests.last.url.queryParameters['path'], r'E:\Zenetár\Kovács Trió');
    expect((dir.parent, dir.folders.single.quality, dir.breadcrumbs.single.name), (r'E:\Zenetár', Quality.hires, 'Zenetár'));
    expect((await c.folderTracks(r'E:\Zenetár')).single.id, 5);
    expect((await c.artistLetters()).single.letter, 'K');
    expect((await c.favoriteTracks()).total, 1);
  });

  test('stream és borító címe', () {
    final c = VelaClient(_base);
    expect(c.streamUri(12).toString(), 'http://vela.local:8080/api/tracks/12/stream');
    expect(c.streamUri(12, format: 'flac').toString(), 'http://vela.local:8080/api/tracks/12/stream?format=flac');
    expect(c.coverUri('abc', size: 256).toString(), 'http://vela.local:8080/api/covers/abc?size=256');
  });
}
