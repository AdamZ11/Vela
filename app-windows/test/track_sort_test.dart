import 'package:flutter_test/flutter_test.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela/src/library/widgets.dart';

Track _t(int id, {double? bpm, String? camelot, double? loudness, String title = 'x'}) => Track(
      id: id,
      title: title,
      format: 'FLAC 16/44',
      quality: Quality.cd,
      codec: 'FLAC',
      sampleRate: 44100,
      channels: 2,
      dsd: false,
      fileSize: 0,
      fileName: '$id.flac',
      albumId: 1,
      versionId: 1,
      albumTitle: 'Tengerpart',
      albumArtist: 'Nordlicht Kvartett',
      bpm: bpm,
      camelot: camelot,
      loudness: loudness,
    );

void main() {
  test('oszlopfej: növekvő, csökkenő, majd alapértelmezett; csak egy oszlop', () {
    var s = ColumnSort.next(null, TrackColumn.bpm);
    expect(s, const ColumnSort(TrackColumn.bpm));
    s = ColumnSort.next(s, TrackColumn.bpm);
    expect(s, const ColumnSort(TrackColumn.bpm, descending: true));
    expect(ColumnSort.next(s, TrackColumn.bpm), isNull);
    expect(ColumnSort.next(s, TrackColumn.key), const ColumnSort(TrackColumn.key));
  });

  test('rendezés: a hiányzó érték mindkét irányban a végén', () {
    final list = [_t(1, bpm: 120), _t(2), _t(3, bpm: 90), _t(4, bpm: 128)];
    expect(sortedOrder(list, null), [0, 1, 2, 3]);
    expect(sortedOrder(list, const ColumnSort(TrackColumn.bpm)), [2, 0, 3, 1]);
    expect(sortedOrder(list, const ColumnSort(TrackColumn.bpm, descending: true)), [3, 0, 2, 1]);
  });

  test('hangnem a Camelot-kerék szerint, hangosság dB-ben', () {
    final list = [_t(1, camelot: '10B'), _t(2, camelot: '9A'), _t(3, camelot: '2A'), _t(4, camelot: '9B')];
    expect(sortedOrder(list, const ColumnSort(TrackColumn.key)), [2, 1, 3, 0]);
    final loud = [_t(1, loudness: -7.3), _t(2, loudness: -17.8)];
    expect(sortedOrder(loud, const ColumnSort(TrackColumn.loudness)), [1, 0]);
    expect(formatDb(-7.3), '−7,3');
  });

  test('magyar hangnév', () {
    expect(_t(1).keyName, isNull);
    expect(const Track(id: 1, title: '', format: '', quality: Quality.cd, codec: '', sampleRate: 0, channels: 2, dsd: false, fileSize: 0, fileName: '', albumId: 0, versionId: 0, albumTitle: '', albumArtist: '', keyTonic: 'F#', keyScale: 'minor').keyName, 'fisz-moll');
    expect(const Track(id: 1, title: '', format: '', quality: Quality.cd, codec: '', sampleRate: 0, channels: 2, dsd: false, fileSize: 0, fileName: '', albumId: 0, versionId: 0, albumTitle: '', albumArtist: '', keyTonic: 'Bb', keyScale: 'major').keyName, 'B-dúr');
  });
}
