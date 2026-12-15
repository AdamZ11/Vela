import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

/// Egy oldal a zenetárban.
@immutable
sealed class Dest {
  const Dest();
}

final class HomeDest extends Dest {
  const HomeDest();
  @override
  bool operator ==(Object other) => other is HomeDest;
  @override
  int get hashCode => 1;
}

/// Felfedezés: napi mixek, rádió, hangulat-mix, ajánlott albumok.
final class DiscoverDest extends Dest {
  const DiscoverDest();
  @override
  bool operator ==(Object other) => other is DiscoverDest;
  @override
  int get hashCode => 7;
}

final class SearchDest extends Dest {
  const SearchDest([this.query = '']);
  final String query;
  @override
  bool operator ==(Object other) => other is SearchDest && other.query == query;
  @override
  int get hashCode => query.hashCode;
}

/// Albumok; [artistId]-val egy előadó albumai.
final class AlbumsDest extends Dest {
  const AlbumsDest({this.artistId, this.artistName});
  final int? artistId;
  final String? artistName;
  @override
  bool operator ==(Object other) => other is AlbumsDest && other.artistId == artistId;
  @override
  int get hashCode => Object.hash('albumok', artistId);
}

final class AlbumDest extends Dest {
  const AlbumDest(this.id, {this.versionId});
  final int id;
  final int? versionId;
  @override
  bool operator ==(Object other) => other is AlbumDest && other.id == id && other.versionId == versionId;
  @override
  int get hashCode => Object.hash(id, versionId);
}

final class TracksDest extends Dest {
  const TracksDest();
  @override
  bool operator ==(Object other) => other is TracksDest;
  @override
  int get hashCode => 2;
}

/// Előadók (rács, betű szerinti ugrással).
final class ArtistsDest extends Dest {
  const ArtistsDest();
  @override
  bool operator ==(Object other) => other is ArtistsDest;
  @override
  int get hashCode => 4;
}

/// Egy előadó oldala.
final class ArtistDest extends Dest {
  const ArtistDest(this.id);
  final int id;
  @override
  bool operator ==(Object other) => other is ArtistDest && other.id == id;
  @override
  int get hashCode => Object.hash('előadó', id);
}

/// Mappák: [path] nélkül a figyelt mappák.
final class FoldersDest extends Dest {
  const FoldersDest([this.path]);
  final String? path;
  @override
  bool operator ==(Object other) => other is FoldersDest && other.path == path;
  @override
  int get hashCode => Object.hash('mappa', path);
}

/// A lejátszási listák rácsa.
final class PlaylistsDest extends Dest {
  const PlaylistsDest();
  @override
  bool operator ==(Object other) => other is PlaylistsDest;
  @override
  int get hashCode => 5;
}

/// Egy lista oldala; [id] nélkül a „Kedvenc dalok”.
final class PlaylistDest extends Dest {
  const PlaylistDest([this.id]);
  final int? id;
  bool get favorites => id == null;
  @override
  bool operator ==(Object other) => other is PlaylistDest && other.id == id;
  @override
  int get hashCode => Object.hash('lista', id);
}

final class SettingsDest extends Dest {
  const SettingsDest({this.section});

  /// A megnyitandó rész (pl. `automix`); az egyenlőségbe nem számít bele.
  final String? section;
  @override
  bool operator ==(Object other) => other is SettingsDest;
  @override
  int get hashCode => 3;
}

/// A videók (klipek, koncertek).
final class VideosDest extends Dest {
  const VideosDest();
  @override
  bool operator ==(Object other) => other is VideosDest;
  @override
  int get hashCode => 8;
}

/// Egy videó lejátszója; [autoplay]: megnyitáskor indul.
final class VideoDest extends Dest {
  const VideoDest(this.id, {this.autoplay = false});
  final int id;

  /// Az egyenlőségbe nem számít bele.
  final bool autoplay;
  @override
  bool operator ==(Object other) => other is VideoDest && other.id == id;
  @override
  int get hashCode => Object.hash('videó', id);
}

/// A szóló szám dalszövege.
final class LyricsDest extends Dest {
  const LyricsDest();
  @override
  bool operator ==(Object other) => other is LyricsDest;
  @override
  int get hashCode => 6;
}

/// Az oldalak története (vissza / előre, mint a böngészőben).
@immutable
final class NavState {
  const NavState(this.stack, this.index);
  final List<Dest> stack;
  final int index;

  Dest get current => stack[index];
  bool get canBack => index > 0;
  bool get canForward => index < stack.length - 1;
}

final navProvider = NotifierProvider<NavController, NavState>(NavController.new);

class NavController extends Notifier<NavState> {
  static const _max = 50;

  @override
  NavState build() => const NavState([HomeDest()], 0);

  void go(Dest d) {
    if (state.current == d) return;
    var stack = [...state.stack.sublist(0, state.index + 1), d];
    if (stack.length > _max) stack = stack.sublist(stack.length - _max);
    state = NavState(stack, stack.length - 1);
  }

  /// Az aktuális oldal cseréje (pl. a keresőszó változik), a történet nem nő.
  void replace(Dest d) {
    final stack = [...state.stack];
    stack[state.index] = d;
    state = NavState(stack, state.index);
  }

  void back() {
    if (state.canBack) state = NavState(state.stack, state.index - 1);
  }

  void forward() {
    if (state.canForward) state = NavState(state.stack, state.index + 1);
  }
}

/// A „Most szól” képernyő nyitva van-e a zenetár fölött.
final nowPlayingOpenProvider = NotifierProvider<NowPlayingOpen, bool>(NowPlayingOpen.new);

class NowPlayingOpen extends Notifier<bool> {
  @override
  bool build() => false;
  void open() => state = true;
  void close() => state = false;
  void toggle() => state = !state;
}
