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
    final page = await c.albums(quality: Quality.hires, sort: 'added', limit: 20);
    expect(seen.headers['authorization'], 'Bearer tok');
    expect(seen.url.queryParameters, {'quality': 'hires', 'sort': 'added', 'limit': '20', 'offset': '0'});
    expect(page.total, 41);
    final a = page.items.single;
    expect(a.artist.name, 'Kovács Trió');
    expect(a.codecLabel, 'FLAC');
    expect(a.resolution, '24/96');
    expect(a.quality, Quality.hires);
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

  test('stream és borító címe', () {
    final c = VelaClient(_base);
    expect(c.streamUri(12).toString(), 'http://vela.local:8080/api/tracks/12/stream');
    expect(c.streamUri(12, format: 'flac').toString(), 'http://vela.local:8080/api/tracks/12/stream?format=flac');
    expect(c.coverUri('abc', size: 256).toString(), 'http://vela.local:8080/api/covers/abc?size=256');
  });
}
