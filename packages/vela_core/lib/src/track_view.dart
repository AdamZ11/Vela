import 'package:flutter/foundation.dart';
import 'package:flutter/painting.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:vela_api/vela_api.dart' as api;
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

import 'cover_color.dart';
import 'covers.dart';
import 'paths.dart';
import 'player_controller.dart';

/// A szerver minőségi osztályának színe a címkéken.
TagTone toneOfServer(api.Quality q) => switch (q) {
      api.Quality.hires => TagTone.hiRes,
      api.Quality.dsd => TagTone.dsd,
      api.Quality.cd => TagTone.cd,
      api.Quality.lossy => TagTone.lossy,
      api.Quality.mqa => TagTone.mqa,
    };

/// Rövid felbontás a sávokon: `24/96`, `16/44,1`, `DSD128`.
String shortResolution(SourceFormat f) {
  if (f.dsd) return f.label;
  final k = f.sampleRate / 1000;
  final rate = k == k.roundToDouble() ? '${k.round()}' : k.toStringAsFixed(1).replaceAll('.', ',');
  return '${f.bits ?? 16}/$rate';
}

/// A felületnek egy szám, akár helyi fájl, akár a szerver száma.
@immutable
final class TrackView {
  const TrackView({
    required this.title,
    this.artist,
    this.album,
    this.cover,
    this.format,
    this.chips = const [],
    this.duration,
    this.details = const [],
    this.unplayable = false,
    this.explicit = false,
  });

  final String title;
  final String? artist;
  final String? album;
  final ImageProvider? cover;

  /// A helyi fájlból olvasott formátum (szerverszámnál a motor jelzi lejátszáskor).
  final SourceFormat? format;

  /// Formátumcímkék, amíg a motor nem jelzett (szerverszám).
  final List<(String, TagTone)> chips;
  final Duration? duration;

  /// A Fájl fül sorai (név, érték).
  final List<(String, String)> details;
  final bool unplayable;

  /// Szókimondó tartalom (EXPLICIT).
  final bool explicit;
}

/// Az MQA leírása a Fájl fülön: `eredetileg 192 kHz · a DAC bontja ki`.
String mqaDescription(int? originalRate) {
  final rate = originalRate == null ? null : originalRate / 1000;
  final shown = rate == null ? null : (rate == rate.roundToDouble() ? '${rate.round()}' : rate.toStringAsFixed(1).replaceAll('.', ','));
  return [if (shown != null) 'eredetileg $shown kHz', 'a DAC bontja ki, ha bit-perfect kapja'].join(' · ');
}

final trackViewProvider = Provider.autoDispose.family<TrackView, QueueItem>((ref, item) {
  final track = item.track;
  if (track != null) {
    return TrackView(
      title: track.title,
      artist: track.shownArtist,
      album: track.albumTitle,
      cover: ref.watch(coverImageProvider((track.cover, 512))),
      chips: [
        (track.resolution, toneOfServer(track.quality)),
        if (track.codecLabel != track.resolution) (track.codecLabel, TagTone.neutral),
        if (track.mqa) ('MQA', TagTone.mqa),
      ],
      explicit: track.explicit,
      duration: track.duration,
      details: [
        ('Fájl', track.fileName),
        ('Méret', formatBytes(track.fileSize)),
        ('Album', '${track.albumTitle} · ${track.albumArtist}'),
        if (track.year != null) ('Év', '${track.year}'),
        if (track.trackNo != null) ('Sorszám', [track.trackNo, if (track.discNo != null) '${track.discNo}. lemez'].join(' · ')),
        if (track.mqa) ('MQA', mqaDescription(track.mqaOriginalRate)),
        ('Forrás', 'a szerverről'),
      ],
    );
  }
  final meta = ref.watch(trackMetaProvider(item.location));
  final m = meta.value;
  final f = m?.format;
  return TrackView(
    title: trackTitle(item.location, m?.title),
    artist: m?.artist,
    album: m?.album,
    cover: m?.cover == null ? null : MemoryImage(m!.cover!),
    format: f,
    duration: f?.durationSecs == null ? null : Duration(milliseconds: (f!.durationSecs! * 1000).round()),
    details: [
      ('Fájl', item.location),
      if (m != null) ('Méret', formatBytes(m.fileSize)),
      if (m?.year != null) ('Év', '${m!.year}'),
      if (m?.track != null) ('Sorszám', [m!.track, if (m.disc != null) '${m.disc}. lemez'].join(' · ')),
    ],
    unplayable: m != null && f == null,
  );
});

/// A háttér színe a szám borítójából.
final queueItemColorProvider = Provider.autoDispose.family<Color, QueueItem?>((ref, item) {
  if (item == null) return fallbackCoverColor;
  final cover = item.track?.cover;
  if (item.isServer) {
    return cover == null ? fallbackCoverColor : ref.watch(serverCoverColorProvider(cover)).value ?? fallbackCoverColor;
  }
  return ref.watch(coverColorProvider(item.location)).value ?? fallbackCoverColor;
});
