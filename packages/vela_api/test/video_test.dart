import 'package:test/test.dart';
import 'package:vela_api/vela_api.dart';

void main() {
  test('videó: felbontás, HDR, kodek és hangsáv röviden', () {
    final v = Video.fromJson({
      'id': 3,
      'title': 'Élő a Partvonalon',
      'kind': 'koncert',
      'durationMs': 4862000,
      'container': 'matroska,webm',
      'videoCodec': 'hevc',
      'width': 3840,
      'height': 2160,
      'hdr': 'hdr10',
      'audioCodec': 'flac',
      'audioRate': 48000,
      'audioBits': 24,
      'audioChannels': 6,
      'audioReady': true,
      'fileSize': 1,
      'chapterCount': 15,
    });
    expect(v.isConcert, isTrue);
    expect(v.resolution, '4K');
    expect(v.dynamicRange, 'HDR10');
    expect(v.codecLabel, 'HEVC');
    expect(v.isHevc, isTrue);
    expect(v.audioLabel, 'FLAC 5.1 · 24/48');
  });

  test('videó: a fejezet az időnél', () {
    final d = VideoDetails.fromJson({
      'id': 3,
      'title': 'x',
      'kind': 'koncert',
      'durationMs': 600000,
      'audioState': 'kesz',
      'chapters': [
        {'startMs': 10000, 'endMs': 300000, 'title': 'Partvonal', 'trackQuality': 'hires', 'trackFormat': 'FLAC 24/96'},
        {'startMs': 300000, 'endMs': 600000, 'title': 'Világítótorony'},
      ],
    });
    expect(d.chapterAt(const Duration(seconds: 5)), -1);
    expect(d.chapterAt(const Duration(minutes: 1)), 0);
    expect(d.chapterAt(const Duration(minutes: 5)), 1);
    expect(d.chapters.first.trackQuality, Quality.hires);
  });
}
