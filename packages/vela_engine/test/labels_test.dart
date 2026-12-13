import 'package:flutter_test/flutter_test.dart';
import 'package:vela_engine/vela_engine.dart';

const dsd128 = SourceFormat(codec: 'dsf', label: 'DSD128', sampleRate: 5644800, dsd: true, channels: 2);
const flac2496 = SourceFormat(codec: 'flac', label: 'FLAC 24/96', sampleRate: 96000, bits: 24, dsd: false, channels: 2);
const cd = SourceFormat(codec: 'flac', label: 'FLAC 16/44,1', sampleRate: 44100, bits: 16, dsd: false, channels: 2);
const opus = SourceFormat(codec: 'opus', label: 'Opus 48', sampleRate: 48000, bits: 24, dsd: false, channels: 2);

void main() {
  test('mintavétel és DSD-bitráta', () {
    expect(formatRate(44100), '44,1 kHz');
    expect(formatRate(96000), '96 kHz');
    expect(formatRate(352800), '352,8 kHz');
    expect(formatRate(2822400), '2,8224 MHz');
    expect(formatRate(5644800), '5,6448 MHz');
    expect(formatRate(11289600), '11,2896 MHz');
  });

  test('minőség', () {
    expect(qualityOf(opus), Quality.lossy);
    expect(qualityLabel(opus), 'Veszteséges');
    expect(sourceChips(opus)[1].text, 'Opus · 48 kHz');
    expect(sourceLine(opus), 'Opus · veszteséges · 48 kHz');
    expect(qualityOf(dsd128), Quality.dsd);
    expect(qualityOf(flac2496), Quality.hiRes);
    expect(qualityOf(cd), Quality.cd);
    const cd48 = SourceFormat(codec: 'wav', label: 'WAV 16/48', sampleRate: 48000, bits: 16, dsd: false, channels: 2);
    expect(qualityOf(cd48), Quality.cd);
  });

  test('a Most szól képernyő címkéi (a terv szerint)', () {
    expect(sourceChips(dsd128), const [
      FormatChip('DSD128', Quality.dsd),
      FormatChip('DSF · 5,6448 MHz · 1 bit'),
      FormatChip('2.0'),
    ]);
    expect(sourceChips(flac2496), const [
      FormatChip('Hi-Res', Quality.hiRes),
      FormatChip('FLAC · 96 kHz · 24 bit'),
      FormatChip('2.0'),
    ]);
  });

  test('jelút', () {
    expect(sourceLine(dsd128), 'DSF · DSD128 · 5,6448 MHz · 1 bit');
    expect(sourceLine(cd), 'FLAC · 16 bit · 44,1 kHz');
    expect(decoderLine(dsd128), 'Natív DSD, átalakítás nélkül');
    expect(
      transportLine(const OutputFormat(rate: 352800, channels: 2, containerBits: 32, validBits: 24, dop: true, nativeDsd: false, shared: false)),
      'DoP · 24 bit / 352,8 kHz konténer',
    );
    expect(
      transportLine(const OutputFormat(rate: 44100, channels: 2, containerBits: 32, validBits: 24, dop: false, nativeDsd: false, shared: false)),
      'PCM · 24 bit, 32 bites tárolóban · 44,1 kHz',
    );
    expect(
      transportLine(const OutputFormat(rate: 96000, channels: 2, containerBits: 24, validBits: 24, dop: false, nativeDsd: false, shared: false)),
      'PCM · 24 bit · 96 kHz',
    );
    expect(outputLine('FiiO BTR17'), 'FiiO BTR17 · kizárólagos mód · hangerő a DAC-on');
    expect(
      transportLine(const OutputFormat(rate: 705600, channels: 2, containerBits: 8, validBits: 8, dop: false, nativeDsd: true, shared: false)),
      'Natív DSD · DSD128 · 5,6448 MHz',
    );
    expect(outputLine('FiiO ASIO Driver', asio: true), 'FiiO ASIO Driver · ASIO · hangerő a DAC-on');
    // Android: a rendszer keverőjén át, a DSD PCM-ként; ill. bit-perfect USB DAC-kal.
    const mixed = OutputFormat(rate: 88200, channels: 2, containerBits: 32, validBits: 24, dop: false, nativeDsd: false, shared: true);
    expect(transportLine(mixed), 'PCM · 24 bit, 32 bites tárolóban · 88,2 kHz · a rendszer keverőjén át');
    expect(decoderLine(dsd128, mixed), 'DSD → PCM átalakítás · 88,2 kHz');
    expect(outputLine('Android-kimenet', shared: true), 'Android-kimenet · megosztott mód · a rendszer keverője');
    expect(outputLine('FiiO BTR17', usb: true), 'FiiO BTR17 · bit-perfect USB · hangerő a DAC-on');
    expect(isAsioDevice('asio:FiiO ASIO Driver'), isTrue);
    expect(isAsioDevice(r'{0.0.0.00000000}.{1234}'), isFalse);
    expect(isAsioDevice(null), isFalse);
  });

  test('idő és méret', () {
    expect(formatTime(const Duration(seconds: 121)), '2:01');
    expect(formatTime(const Duration(seconds: 367)), '6:07');
    expect(formatTime(const Duration(hours: 1, minutes: 2, seconds: 3)), '1:02:03');
    expect(formatTime(const Duration(seconds: -3)), '0:00');
    expect(formatBytes(53370000), '50,9 MB');
    expect(formatBytes(900000), '879 kB');
  });

  test('tartási szabály', () {
    expect(const HoldPolicy.forever().millis, -1);
    expect(const HoldPolicy.releaseImmediately().millis, 0);
    expect(const HoldPolicy.forDuration(Duration(seconds: 30)).millis, 30000);
    expect(HoldPolicy.fromMillis(30000), const HoldPolicy.forDuration(Duration(seconds: 30)));
    expect(HoldPolicy.fromMillis(-5), const HoldPolicy.forever());
  });
}
