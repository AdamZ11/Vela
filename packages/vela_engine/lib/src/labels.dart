/// A formátumok és a jelút magyar feliratai – a Windows és az Android app közösen használja.
library;

import 'rust/api/library.dart';
import 'rust/api/player.dart';

/// Minőségi kategória (a címke színe ebből jön).
enum Quality { hiRes, dsd, cd, lossy }

/// Egy formátumcímke („chip”) szövege és – ha van – minőségi színe.
final class FormatChip {
  const FormatChip(this.text, [this.quality]);
  final String text;
  final Quality? quality;

  @override
  bool operator ==(Object other) => other is FormatChip && other.text == text && other.quality == quality;

  @override
  int get hashCode => Object.hash(text, quality);

  @override
  String toString() => quality == null ? text : '$text ($quality)';
}

/// Veszteséges kodek-e (a motor ezek közül az Opust játssza le: a szerver mobilnetes
/// átkódolása).
bool isLossyCodec(String codec) => const {'opus', 'vorbis', 'mp3', 'aac'}.contains(codec.toLowerCase());

/// Hi-Res: 16 bitnél több vagy 48 kHz fölötti PCM. Veszteséges: a mobilnetes Opus.
Quality qualityOf(SourceFormat f) {
  if (f.dsd) return Quality.dsd;
  if (isLossyCodec(f.codec)) return Quality.lossy;
  if ((f.bits ?? 16) > 16 || f.sampleRate > 48000) return Quality.hiRes;
  return Quality.cd;
}

String qualityLabel(SourceFormat f) => switch (qualityOf(f)) {
      Quality.dsd => f.label,
      Quality.hiRes => 'Hi-Res',
      Quality.cd => 'CD',
      Quality.lossy => 'Veszteséges',
    };

/// Kodek neve a felületen: FLAC, ALAC, WAV, AIFF, DSF, DFF.
String codecName(String codec) => switch (codec.toLowerCase()) {
      'aif' => 'AIFF',
      'mka' || 'mkv' => 'MKA',
      'opus' => 'Opus',
      'vorbis' => 'Vorbis',
      final c => c.toUpperCase(),
    };

/// Mintavétel / DSD-bitráta: „44,1 kHz”, „96 kHz”, „352,8 kHz”, „5,6448 MHz”.
String formatRate(int hz) {
  if (hz >= 1000000) return '${_decimal(hz / 1e6, 4)} MHz';
  return '${_decimal(hz / 1e3, 1)} kHz';
}

/// Csatornakép: „2.0”, „5.1”.
String channelsLabel(int channels) => switch (channels) {
      1 => '1.0',
      2 => '2.0',
      3 => '2.1',
      4 => '4.0',
      6 => '5.1',
      8 => '7.1',
      _ => '$channels csatorna',
    };

/// A Most szól képernyő formátumcímkéi: minőség · részletek · csatornák.
List<FormatChip> sourceChips(SourceFormat f) => [
      FormatChip(qualityLabel(f), qualityOf(f)),
      FormatChip(f.dsd
          ? '${codecName(f.codec)} · ${formatRate(f.sampleRate)} · 1 bit'
          : isLossyCodec(f.codec)
              ? '${codecName(f.codec)} · ${formatRate(f.sampleRate)}'
              : '${codecName(f.codec)} · ${formatRate(f.sampleRate)} · ${f.bits} bit'),
      FormatChip(channelsLabel(f.channels)),
    ];

/// A jelút „Forrás” sora.
String sourceLine(SourceFormat f) => f.dsd
    ? '${codecName(f.codec)} · ${f.label} · ${formatRate(f.sampleRate)} · 1 bit'
    : isLossyCodec(f.codec)
        ? '${codecName(f.codec)} · veszteséges · ${formatRate(f.sampleRate)}'
        : '${codecName(f.codec)} · ${f.bits} bit · ${formatRate(f.sampleRate)}';

/// A jelút második sora: helyi lejátszásnál a motor (a szerveres lejátszásnál a szerver).
/// [output]: a megnyitott kimenet; ha a DSD PCM-ként megy rajta, az átalakítást mutatja.
String decoderLine(SourceFormat f, [OutputFormat? output]) {
  if (f.dsd && output != null && !output.dop && !output.nativeDsd) {
    return 'DSD → PCM átalakítás · ${formatRate(output.rate)}';
  }
  return f.dsd ? 'Natív DSD, átalakítás nélkül' : 'Bit-pontos dekódolás, átalakítás nélkül';
}

/// A jelút „Átvitel” sora.
String transportLine(OutputFormat o) {
  if (o.nativeDsd) {
    // Natív DSD-nél a keret egy bájt csatornánként: a DSD ráta a nyolcszorosa.
    final dsd = o.rate * 8;
    return 'Natív DSD · DSD${dsd ~/ 44100} · ${formatRate(dsd)}';
  }
  if (o.dop) return 'DoP · ${o.validBits} bit / ${formatRate(o.rate)} konténer';
  final container = o.containerBits != o.validBits ? ', ${o.containerBits} bites tárolóban' : '';
  final mixer = o.shared ? ' · a rendszer keverőjén át' : '';
  return 'PCM · ${o.validBits} bit$container · ${formatRate(o.rate)}$mixer';
}

/// A jelút „Kimenet” sora. [asio]: ASIO-meghajtón szól (különben WASAPI kizárólagos mód);
/// [shared]: a rendszer keverőjén át (Android, bit-perfect USB nélkül); [usb]: Androidon
/// bit-perfect USB DAC.
String outputLine(String device, {bool asio = false, bool shared = false, bool usb = false}) {
  if (shared) return '$device · megosztott mód · a rendszer keverője';
  final mode = asio ? 'ASIO' : usb ? 'bit-perfect USB' : 'kizárólagos mód';
  return '$device · $mode · hangerő a DAC-on';
}

/// ASIO-meghajtó azonosítója-e (`asio:<név>`).
bool isAsioDevice(String? id) => id != null && id.startsWith('asio:');

/// Idő: „2:01”, „1:02:03”.
String formatTime(Duration d) {
  final total = d.isNegative ? 0 : d.inSeconds;
  final h = total ~/ 3600;
  final m = (total % 3600) ~/ 60;
  final s = (total % 60).toString().padLeft(2, '0');
  return h > 0 ? '$h:${m.toString().padLeft(2, '0')}:$s' : '$m:$s';
}

/// Fájlméret: „850 kB”, „50,9 MB”, „1,2 GB”.
String formatBytes(int bytes) {
  if (bytes >= 1 << 30) return '${_decimal(bytes / (1 << 30), 1)} GB';
  if (bytes >= 1 << 20) return '${_decimal(bytes / (1 << 20), 1)} MB';
  return '${(bytes / 1024).ceil()} kB';
}

/// Szám legfeljebb [digits] tizedesjeggyel, a fölösleges nullák nélkül, tizedesvesszővel.
String _decimal(double v, int digits) {
  var s = v.toStringAsFixed(digits);
  if (s.contains('.')) s = s.replaceFirst(RegExp(r'\.?0+$'), '');
  return s.replaceAll('.', ',');
}
