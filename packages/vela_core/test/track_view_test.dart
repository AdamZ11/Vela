import 'package:flutter_test/flutter_test.dart';
import 'package:vela_api/vela_api.dart' as api;
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

void main() {
  test('MQA leírása a Fájl fülön', () {
    expect(mqaDescription(192000), 'eredetileg 192 kHz · a DAC bontja ki, ha bit-perfect kapja');
    expect(mqaDescription(352800), 'eredetileg 352,8 kHz · a DAC bontja ki, ha bit-perfect kapja');
    expect(mqaDescription(null), 'a DAC bontja ki, ha bit-perfect kapja');
  });

  test('a szám megfelelője egy másik verzióban', () {
    final other = [_t(1, 'Apály', no: 1), _t(2, 'Dagály', no: 2), _t(3, 'Dagály', no: 1, disc: 2)];
    expect(matchingTrackIndex(other, _t(9, 'Más cím', no: 2)), 1, reason: 'sorszám szerint');
    expect(matchingTrackIndex(other, _t(9, 'dagály ', no: 1, disc: 2)), 2, reason: 'lemez is számít');
    expect(matchingTrackIndex(other, _t(9, 'APÁLY')), 0, reason: 'sorszám nélkül a cím szerint');
    expect(matchingTrackIndex(other, _t(9, 'Szél', no: 7)), isNull);
  });

  test('az MQA-szűrő színe', () {
    expect(toneOfServer(api.Quality.mqa), TagTone.mqa);
  });
}

api.Track _t(int id, String title, {int? no, int? disc}) => api.Track.fromJson({
      'id': id, 'title': title, 'trackNo': no, 'discNo': disc, 'format': 'FLAC 24/96', 'quality': 'hires', 'codec': 'FLAC',
      'sampleRate': 96000, 'channels': 2, 'dsd': false, 'fileSize': 1, 'fileName': 'x.flac', 'albumId': 1, 'versionId': id,
      'albumTitle': 'Partvonal', 'albumArtist': 'Lidia Mare',
    });
