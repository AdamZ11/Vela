import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:vela_api/vela_api.dart' as api;
import 'package:vela_engine/vela_engine.dart';

import 'library_data.dart' show homeProvider;
import 'session.dart';
import 'settings.dart';

/// Új lejátszó a megadott eszközön (tesztben helyettesíthető). [nativeDsd]: ASIO-n a DSD
/// natívan menjen, ha a meghajtó tudja.
typedef EngineFactory = PlaybackEngine Function({String? deviceId, required HoldPolicy hold, bool nativeDsd});

final engineFactoryProvider = Provider<EngineFactory>(
  (ref) => ({deviceId, required hold, nativeDsd = true}) =>
      RustPlaybackEngine.open(deviceId: deviceId, hold: hold, nativeDsd: nativeDsd),
);

final mediaLibraryProvider = Provider<MediaLibrary>((ref) => const RustMediaLibrary());

/// Egy szám címkéi, borítója, formátuma. Csak amíg látszik, addig marad a memóriában.
final trackMetaProvider = FutureProvider.autoDispose.family<TrackMeta, String>(
  (ref, path) => ref.watch(mediaLibraryProvider).readTrack(path),
);

/// A kimeneti eszközök (a menü megnyitásakor frissül).
final devicesProvider = FutureProvider.autoDispose<List<AudioDevice>>(
  (ref) => ref.watch(mediaLibraryProvider).listDevices(),
);

/// Egy kimenet fajtája és képessége (felismert DAC?); eszközönként egyszer méri fel.
final deviceProfileProvider = FutureProvider.family<DeviceProfile, String>(
  (ref, id) => ref.watch(mediaLibraryProvider).deviceProfile(id),
);

/// Egy kimenet (DAC) adatlapja; `null` az alapértelmezett kimenet.
final dacInfoProvider = FutureProvider.autoDispose.family<List<DacInfoRow>, String?>(
  (ref, id) => ref.watch(mediaLibraryProvider).dacInfo(id),
);

/// A választott kimenet hardveres hangereje (0–1); `null`: a DAC gombjával állítható. Amíg
/// valami figyeli, rendszeresen újra lekérdezi, így a DAC saját gombjával vagy a Windows
/// hangerőjével állított érték is látszik.
final deviceVolumeProvider = StreamProvider.autoDispose<double?>((ref) {
  final id = ref.watch(outputSettingsProvider.select((s) => s.deviceId));
  return pollDeviceVolume(ref, ref.watch(mediaLibraryProvider), id);
});

/// Milyen gyakran kérdezi le a DAC hangerejét, amíg látszik.
const deviceVolumePollInterval = Duration(milliseconds: 700);

/// A [device] hardveres hangereje folyamként: az elsőt azonnal, utána csak a változást adja.
/// A lekérdezés a provider megszűnésekor leáll.
Stream<double?> pollDeviceVolume(Ref ref, MediaLibrary library, String? device) {
  final out = StreamController<double?>();
  double? last;
  var sent = false;
  var busy = false;
  Future<void> poll() async {
    if (busy) return;
    busy = true;
    double? v;
    try {
      v = await library.deviceVolume(device);
    } on Object {
      v = null;
    }
    busy = false;
    if (out.isClosed || (sent && v == last)) return;
    sent = true;
    last = v;
    out.add(v);
  }

  unawaited(poll());
  final timer = Timer.periodic(deviceVolumePollInterval, (_) => poll());
  ref.onDispose(() {
    timer.cancel();
    out.close();
  });
  return out.stream;
}

/// Egy szám a sorban: helyi fájl, vagy a szerver száma (ekkor a [location] a stream címe).
@immutable
final class QueueItem {
  const QueueItem.file(this.location)
      : track = null,
        suggestion = null,
        video = null;
  const QueueItem.server(this.location, api.Track this.track, {this.suggestion}) : video = null;

  /// Egy videó hangsávja: a [track] csak a felületnek (cím, poszter), nem zenetárbeli szám.
  const QueueItem.video(this.location, api.Track this.track, api.Video this.video) : suggestion = null;

  final String location;
  final api.Track? track;

  /// Az ajánló tette a sorba (rádió, mix, automatikus folytatás): miért, milyen tempó, hangnem.
  final api.Suggestion? suggestion;

  /// A videó, ha ez egy videó hangsávja (a kép a videólejátszóban ehhez igazodik).
  final api.Video? video;

  bool get isServer => track != null;
  bool get suggested => suggestion != null;
  bool get isVideo => video != null;

  /// A zenetárbeli szám azonosítója (a videó hangsávjánál nincs).
  int? get libraryTrackId => video == null ? track?.id : null;

  @override
  bool operator ==(Object other) => other is QueueItem && other.location == location && other.track?.id == track?.id;

  @override
  int get hashCode => Object.hash(location, track?.id);
}

/// Honnan szól a sor („Lejátszás innen: Csendes órák · album”).
@immutable
final class PlayingFrom {
  const PlayingFrom(this.name, this.kind, {this.albumId});
  final String name;

  /// `album`, `mappa`, `dalok`, `keresés`, `kezdőlap`, `rádió`, `mix`.
  final String kind;

  /// Végtelen rádió: a sor végén mindig jön folytatás (az automatikus folytatás
  /// beállításától függetlenül).
  bool get isRadio => kind == 'rádió';
  final int? albumId;
}

/// Rövid üzenet a felületnek (hibás fájl, hozzáadott számok…). Az [id] miatt az azonos
/// szövegű, egymás utáni üzenetek is megjelennek.
@immutable
final class Notice {
  const Notice(this.id, this.text);
  final int id;
  final String text;
}

/// Amit a felület a lejátszóból lát.
@immutable
/// Folyamatban lévő Automix-átmenet.
final class ActiveTransition {
  const ActiveTransition({required this.from, required this.to, required this.length, this.step});

  /// A kimenő és a bejövő szám helye a sorban.
  final int? from;
  final int to;
  final Duration length;

  /// A szerver terve erre az átmenetre (tempó, hangnem), ha megvan.
  final api.AutomixStep? step;

  /// A bejövő szám pozíciója az átmenet elején.
  Duration get start => Duration(microseconds: ((step?.inAt ?? 0) * 1e6).round());
}

/// Automix az aktuális sorhoz: a szerver terve a szomszédos számokra és a folyamatban lévő
/// átmenet.
final class AutomixView {
  const AutomixView({this.steps = const {}, this.tempoMatch = true, this.keyMatch = true, this.skipAlbums = true, this.active});

  /// Átmenetek (kimenő, bejövő szám azonosítója) szerint.
  final Map<(int, int), api.AutomixStep> steps;

  /// A szerver beállításai (az admin állítja).
  final bool tempoMatch;
  final bool keyMatch;
  final bool skipAlbums;
  final ActiveTransition? active;

  /// Az átmenet két egymást követő elem között, ha van terv rá.
  api.AutomixStep? between(QueueItem a, QueueItem b) {
    final (x, y) = (a.libraryTrackId, b.libraryTrackId);
    return x == null || y == null ? null : steps[(x, y)];
  }

  AutomixView withActive(ActiveTransition? active) =>
      AutomixView(steps: steps, tempoMatch: tempoMatch, keyMatch: keyMatch, skipAlbums: skipAlbums, active: active);
}

/// Másik eszközön szóló lejátszás, amit ez az app távirányítóként mutat (Vela Connect).
@immutable
final class RemotePlayback {
  const RemotePlayback({
    required this.device,
    required this.name,
    this.platform,
    this.output,
    this.format,
    this.automix = false,
    this.automixLength = 8,
  });

  /// Az eszköz azonosítója (az app munkamenetéé).
  final int device;
  final String name;
  final api.DevicePlatform? platform;

  /// A kimenet, amire szól (pl. „Topping G5 · USB”).
  final String? output;

  /// A szóló szám formátuma és jelútja a lejátszó eszközön.
  final String? format;
  final bool automix;
  final double automixLength;
}

/// Amit a Connect átad a lejátszónak egy távoli eszközről: a sora és az állapota.
final class RemoteMirror {
  const RemoteMirror({required this.device, required this.queue, required this.revision, this.state, required this.receivedAt});
  final api.ConnectDevice device;
  final List<api.RemoteQueueItem> queue;
  final int revision;
  final api.RemotePlayerState? state;

  /// Mikor jött az állapot (ehhez képest számolja előre a pozíciót).
  final DateTime receivedAt;
}

/// A Connect vezérlője: távoli módban a lejátszó ide küldi a parancsokat.
abstract interface class RemoteControl {
  void send(api.ConnectCommand command);

  /// Helyi lejátszás indul (pl. fájl megnyitása): a távoli mód véget ér.
  void goLocal();
}

final class PlayerViewState {
  const PlayerViewState({
    this.queue = const [],
    this.index,
    this.state = PlaybackState.stopped,
    this.position = Duration.zero,
    this.source,
    this.output,
    this.verdict,
    this.device,
    this.deviceOpen = false,
    this.outputError,
    this.notice,
    this.from,
    this.shuffle = false,
    this.automix = const AutomixView(),
    this.remote,
    this.loading = false,
  });

  final List<QueueItem> queue;

  /// A szóló (vagy épp induló) szám helye a sorban.
  final int? index;
  final PlaybackState state;
  final Duration position;

  /// A szóló szám formátuma, a kimenet formátuma és a jelút – a motor jelzése szerint.
  final SourceFormat? source;
  final OutputFormat? output;
  final PathVerdict? verdict;

  /// A legutóbb megnyitott kimeneti eszköz neve.
  final String? device;
  final bool deviceOpen;

  /// A kimenet hibája (pl. kihúzták a DAC-ot); ilyenkor a lejátszás szünetel.
  final String? outputError;
  final Notice? notice;
  final PlayingFrom? from;

  /// Véletlen sorrend: a „Következik” keverve (kikapcsoláskor visszaáll az eredeti sorrend).
  final bool shuffle;
  final AutomixView automix;

  /// Ha nem ez az eszköz szól: a lejátszó eszköz (Vela Connect). Ilyenkor a sor és az állapot
  /// az övé, a parancsok oda mennek.
  final RemotePlayback? remote;
  bool get isRemote => remote != null;

  /// Töltődik: ugrás vagy tekerés után, amíg meg nem szólal, és ha lejátszás közben elfogy
  /// az adat (lassú kapcsolat). A lejátszógomb ilyenkor forog, és nem nyomható.
  final bool loading;

  /// Az átmenet a szóló szám után, ha keverés lesz.
  api.AutomixStep? get nextTransition {
    final i = index;
    if (i == null || i + 1 >= queue.length) return null;
    final step = automix.between(queue[i], queue[i + 1]);
    return step != null && step.kind.mixes ? step : null;
  }

  bool get playing => state == PlaybackState.playing;

  /// A „Következik”: a szóló szám utáni elemek (ha nincs szóló, az egész sor).
  List<QueueItem> get upcoming => index == null ? queue : queue.sublist(math.min(index! + 1, queue.length));

  /// Az első „következő” elem helye a sorban.
  int get upcomingStart => index == null ? 0 : math.min(index! + 1, queue.length);
  bool get hasQueue => queue.isNotEmpty;
  QueueItem? get current => index != null && index! < queue.length ? queue[index!] : null;

  /// A szóló helyi fájl útja (szerverszámnál `null`).
  String? get currentPath => current?.isServer == false ? current!.location : null;
  Duration? get duration {
    final secs = source?.durationSecs;
    if (secs != null) return Duration(microseconds: (secs * 1e6).round());
    // Távvezérléskor nincs helyi forrás: a szám hossza a zenetárból.
    return remote != null ? current?.track?.duration : null;
  }

  PlayerViewState copyWith({
    List<QueueItem>? queue,
    int? Function()? index,
    PlaybackState? state,
    Duration? position,
    SourceFormat? Function()? source,
    OutputFormat? Function()? output,
    PathVerdict? Function()? verdict,
    String? Function()? device,
    bool? deviceOpen,
    String? Function()? outputError,
    Notice? notice,
    PlayingFrom? Function()? from,
    bool? shuffle,
    AutomixView? automix,
    RemotePlayback? Function()? remote,
    bool? loading,
  }) =>
      PlayerViewState(
        queue: queue ?? this.queue,
        index: index != null ? index() : this.index,
        state: state ?? this.state,
        position: position ?? this.position,
        source: source != null ? source() : this.source,
        output: output != null ? output() : this.output,
        verdict: verdict != null ? verdict() : this.verdict,
        device: device != null ? device() : this.device,
        deviceOpen: deviceOpen ?? this.deviceOpen,
        outputError: outputError != null ? outputError() : this.outputError,
        notice: notice ?? this.notice,
        from: from != null ? from() : this.from,
        shuffle: shuffle ?? this.shuffle,
        automix: automix ?? this.automix,
        remote: remote != null ? remote() : this.remote,
        loading: loading ?? this.loading,
      );
}

final playerProvider = NotifierProvider<PlayerController, PlayerViewState>(PlayerController.new);

/// A lejátszó vezérlése és az események → felületi állapot.
class PlayerController extends Notifier<PlayerViewState> {
  PlaybackEngine? _engine;
  StreamSubscription<EngineEvent>? _events;
  var _noticeId = 0;

  /// A jelenlegi sorból már jelentett számok helye (a szerver „előzményei”).
  final _reported = <int>{};

  /// A töltés jelzése: a hallgató ugrott vagy tekert, és még nem szólal (a pozíció nem lépett).
  var _awaiting = false;

  /// Tekerés után a motor még a régi helyről jelezhet (amíg a letöltés várat): addig a
  /// pozíciója nem írja felül a kért helyet, különben a sáv visszaugrana.
  DateTime? _seekSent;
  DateTime _lastAdvance = DateTime.now();

  /// Ennyi ideig nem lépő pozíció lejátszás közben: elfogyott az adat.
  static const _stallAfter = Duration(milliseconds: 1200);
  static const _seekGuard = Duration(seconds: 15);

  void _await({bool seek = false}) {
    if (state.remote != null) return;
    _awaiting = true;
    _lastAdvance = DateTime.now();
    if (seek) _seekSent = _lastAdvance;
    _updateLoading();
  }

  void _updateLoading() {
    final s = state;
    final stalled = s.playing && DateTime.now().difference(_lastAdvance) > _stallAfter;
    final loading = s.remote == null && s.playing && (_awaiting || stalled);
    if (loading != s.loading) state = s.copyWith(loading: loading);
  }

  /// Véletlen sorrendnél a „Következik” eredeti sorrendje (a kikapcsoláshoz).
  List<QueueItem>? _ordered;
  final _random = math.Random();

  /// Az automatikus folytatás: melyik sorhoz (új sornál nő), fut-e kérés, és melyik sornál
  /// nem jött több javaslat (ott nem próbálja újra).
  var _generation = 0;
  var _continuing = false;
  int? _continueExhausted;

  /// Automix: fut-e tervkérés, kell-e utána újra (közben változott a sor), és kapott-e a
  /// motor átmeneteket.
  var _planning = false;
  var _planDirty = false;
  var _transitionsSet = false;

  /// Vela Connect: a vezérlő, a távoli eszköz utolsó állapota és a pozíció léptetője.
  RemoteControl? _remote;
  RemoteMirror? _mirror;
  Timer? _remoteTicker;

  @override
  PlayerViewState build() {
    ref.onDispose(_closeEngine);
    ref.onDispose(() => _remoteTicker?.cancel());
    _openEngine(ref.read(outputSettingsProvider));
    ref.listen(sessionProvider, (_, next) => _applyAuth(next.value));
    try {
      ref.listen(automixSettingsProvider, (prev, next) {
        if (prev?.on != next.on || prev?.length != next.length) _refreshAutomix();
      });
    } catch (_) {
      // Beállítások nélkül (tesztben) nincs Automix.
    }
    ref.listen(outputSettingsProvider, (prev, next) {
      // A DSD módja csak ASIO-n számít; váltáskor újranyitjuk a kimenetet.
      if (prev?.deviceId != next.deviceId || (next.asio && prev?.nativeDsd != next.nativeDsd)) {
        _switchDevice(next);
      } else if (prev?.hold != next.hold) {
        _engine?.hold = next.hold;
      }
    });
    return const PlayerViewState();
  }

  void _openEngine(OutputSettings settings) {
    final engine =
        ref.read(engineFactoryProvider)(deviceId: settings.deviceId, hold: settings.hold, nativeDsd: settings.nativeDsd);
    _engine = engine;
    _events = engine.events.listen(_onEvent);
    _applyAuth(ref.read(sessionProvider).value);
  }

  /// A szerverről játszott számokhoz a bejelentkezés tokenje.
  void _applyAuth(SessionState? session) {
    _engine?.setServerAuth(session is LoggedIn ? session.token : null);
    // Kijelentkezéskor a szerver számai nem szólhatnak tovább.
    if (session is LoggedOut && state.queue.any((q) => q.isServer)) {
      _engine?.stop();
      _reported.clear();
      state = PlayerViewState(device: state.device, deviceOpen: state.deviceOpen);
    }
  }

  void _closeEngine() {
    unawaited(_events?.cancel());
    final engine = _engine;
    _events = null;
    _engine = null;
    if (engine != null) unawaited(engine.dispose());
  }

  /// Másik eszközre vált: a régi lejátszó elengedi a DAC-ot, az új ugyanonnan folytatja.
  void _switchDevice(OutputSettings settings) {
    final s = state;
    _closeEngine();
    _openEngine(settings);
    state = s.copyWith(deviceOpen: false, output: () => null, verdict: () => null, outputError: () => null);
    final index = s.index;
    if (s.queue.isEmpty || index == null || s.state == PlaybackState.stopped || s.state == PlaybackState.ended) return;
    final engine = _engine!;
    engine.load([for (final q in s.queue) q.location], start: index);
    if (s.position > const Duration(seconds: 1)) engine.seek(s.position);
    if (s.state == PlaybackState.paused) engine.pause();
  }

  void _onEvent(EngineEvent e) {
    if (state.remote != null) {
      // Távoli módban a helyi motor áll; csak a kimeneti eszköz adatai frissülnek.
      switch (e) {
        case DeviceOpened():
          state = state.copyWith(device: () => e.device, deviceOpen: true);
        case DeviceReleased():
          state = state.copyWith(deviceOpen: false);
        case _:
      }
      return;
    }
    switch (e) {
      case TrackStarted():
        final active = state.automix.active;
        state = state.copyWith(
          index: () => e.index,
          source: () => e.source,
          output: () => e.output,
          verdict: () => e.verdict,
          position: active?.to == e.index ? active!.start : Duration.zero,
          automix: active != null && active.to != e.index ? state.automix.withActive(null) : null,
        );
        _lastAdvance = DateTime.now();
        _updateLoading();
        _maybeContinue();
        _refreshAutomix();
      case TransitionStarted():
        final q = state.queue;
        final step = e.from != null && e.from! < q.length && e.to < q.length ? state.automix.between(q[e.from!], q[e.to]) : null;
        state = state.copyWith(
          automix: state.automix.withActive(ActiveTransition(from: e.from, to: e.to, length: _dur(e.secs), step: step)),
        );
      case PathChanged():
        state = state.copyWith(verdict: () => e.verdict, automix: state.automix.withActive(null));
      case Seeked():
        _seekSent = null;
        // Szünetben nincs mire várni: folytatáskor azonnal szól.
        if (!state.playing) _awaiting = false;
        state = state.copyWith(index: () => e.index, position: _dur(e.secs));
        _updateLoading();
      case PositionChanged():
        final sent = _seekSent;
        if (sent != null && DateTime.now().difference(sent) < _seekGuard && e.index == state.index) {
          // A tekerés még nem érkezett meg a motorhoz: a régi helyet nem mutatjuk.
          break;
        }
        _seekSent = null;
        final position = _dur(e.secs);
        if (e.index == state.index && position > state.position) {
          _awaiting = false;
          _lastAdvance = DateTime.now();
        }
        state = state.copyWith(index: () => e.index, position: position);
        _maybeReport(e.index);
        _updateLoading();
      case StateChanged():
        if (e.state == PlaybackState.playing && !state.playing) _lastAdvance = DateTime.now();
        if (e.state != PlaybackState.playing) _awaiting = false;
        state = state.copyWith(state: e.state, outputError: e.state == PlaybackState.playing ? () => null : null);
        _updateLoading();
      case DeviceOpened():
        state = state.copyWith(device: () => e.device, output: () => e.output, deviceOpen: true, outputError: () => null);
      case DeviceReleased():
        state = state.copyWith(deviceOpen: false);
      case TrackFailed():
        final item = e.index < state.queue.length ? state.queue[e.index] : null;
        _notify('Nem játszható: ${item?.track?.title ?? _name(e.path)} – ${e.message}');
      case OutputFailed():
        _awaiting = false;
        state = state.copyWith(outputError: () => e.message, deviceOpen: false, loading: false);
    }
  }

  void _notify(String text) => state = state.copyWith(notice: Notice(++_noticeId, text));

  /// Fájlok és mappák megnyitása: új sor (és lejátszás), vagy [append] esetén a sor végére.
  Future<void> openPaths(List<String> paths, {bool append = false}) async {
    // Helyi fájl csak itt szólhat: a távoli mód véget ér.
    if (state.remote != null) _remote?.goLocal();
    final List<String> files;
    try {
      files = await ref.read(mediaLibraryProvider).collectAudioFiles(paths);
    } catch (e) {
      _notify('Nem sikerült megnyitni: $e');
      return;
    }
    if (files.isEmpty) {
      _notify('Nincs benne lejátszható fájl (FLAC, ALAC, WAV, AIFF, DSF, DFF).');
      return;
    }
    final items = [for (final f in files) QueueItem.file(f)];
    if (append && state.hasQueue) {
      _append(items);
    } else {
      _load(items, 0, from: null);
    }
  }

  /// Szerverszámok lejátszása a [start]-adiktól (új sor). [shuffle]: keverve, véletlen
  /// számmal kezdve (a „Keverés” gombok).
  void playTracks(List<api.Track> tracks, {int start = 0, PlayingFrom? from, bool shuffle = false}) {
    if (tracks.isEmpty) return;
    if (state.remote != null) {
      final first = shuffle ? _random.nextInt(tracks.length) : start.clamp(0, tracks.length - 1);
      _toRemote(api.ConnectCommand.load([for (final t in tracks) t.id], start: first));
      if (shuffle) _toRemote(const api.ConnectCommand.shuffle(true));
      return;
    }
    if (shuffle) {
      state = state.copyWith(shuffle: true);
      start = _random.nextInt(tracks.length);
    }
    _load(_serverItems(tracks), start.clamp(0, tracks.length - 1), from: from);
  }

  /// A most szóló szám cseréje egy másik verziójára (pl. 24/96 a CD helyett): a sor marad, és
  /// ugyanonnan folytatódik (szünetben szünetben marad).
  void swapCurrent(api.Track replacement) {
    final s = state;
    final index = s.index;
    final engine = _engine;
    if (s.remote != null || engine == null || index == null || index >= s.queue.length) return;
    final made = _serverItems([replacement]);
    if (made.isEmpty) return;
    final old = s.queue[index];
    final item = QueueItem.server(made.first.location, replacement, suggestion: old.suggestion);
    final queue = [...s.queue]..[index] = item;
    _ordered = _ordered?.map((q) => identical(q, old) ? item : q).toList();
    engine.load([for (final q in queue) q.location], start: index);
    if (s.position > const Duration(seconds: 1)) engine.seek(s.position);
    if (s.state == PlaybackState.paused) engine.pause();
    _await();
    state = state.copyWith(queue: queue, source: () => null, verdict: () => null, outputError: () => null);
  }

  /// Egy videó hangsávja a motoron (új sor, csak ez az egy elem), [start]-tól. A képet a
  /// videólejátszó ehhez igazítja ([VideoSync]). Távvezérlésnél nem indul: a videót ezen az
  /// eszközön nézik.
  bool playVideo(api.Video video, {Duration start = Duration.zero}) {
    if (state.remote != null) return false;
    final session = ref.read(sessionProvider).value;
    if (session is! LoggedIn || !video.audioReady) return false;
    final current = state.current;
    if (current?.video?.id == video.id) {
      if (start > Duration.zero) seek(start);
      play();
      return true;
    }
    _load([QueueItem.video(session.client.videoAudioUri(video.id).toString(), videoTrack(video), video)], 0, from: PlayingFrom(video.title, 'videó'));
    if (start > const Duration(milliseconds: 500)) seek(start);
    return true;
  }

  /// Az ajánló számainak lejátszása (rádió, napi mix, hangulat-mix): új sor, a számok mellett
  /// a javaslat okaival.
  void playSuggestions(List<api.Suggestion> list, {int start = 0, PlayingFrom? from}) {
    if (list.isEmpty) return;
    if (_toRemote(api.ConnectCommand.load([for (final s in list) s.track.id], start: start.clamp(0, list.length - 1)))) return;
    state = state.copyWith(shuffle: false);
    _load(_suggestionItems(list), start.clamp(0, list.length - 1), from: from);
  }

  /// Végtelen rádió egy számból, albumból vagy előadóból ([name]: amit a „Lejátszás innen”
  /// mutat). Ha a szerver még nem elemezte, üzenetben szól.
  Future<bool> startRadio({int? trackId, int? albumId, int? artistId, required String name}) async {
    final session = ref.read(sessionProvider).value;
    if (session is! LoggedIn) return false;
    try {
      final list = await session.client.radio(trackId: trackId, albumId: albumId, artistId: artistId, limit: 25);
      if (list.isEmpty) {
        _notify('Ehhez még nincs elég hasonló szám.');
        return false;
      }
      playSuggestions(list, from: PlayingFrom('$name rádió', 'rádió', albumId: albumId));
      return true;
    } on api.ApiException catch (e) {
      _notify(e.message);
      return false;
    }
  }

  /// „Ne javasold”: a szerver többé nem ajánlja, és a „Következik” javaslatai közül is kikerül.
  Future<void> dontSuggest(api.Track track) async {
    final session = ref.read(sessionProvider).value;
    if (session is! LoggedIn) return;
    try {
      await session.client.setHidden(track.id, true);
    } on api.ApiException catch (e) {
      _notify(e.message);
      return;
    }
    final upcoming = state.upcoming;
    final kept = [for (final q in upcoming) if (!(q.suggested && q.track?.id == track.id)) q];
    if (kept.length != upcoming.length) {
      _ordered?.removeWhere((q) => q.suggested && q.track?.id == track.id);
      _setUpcoming(kept);
    }
    _notify('Többé nem javasoljuk: ${track.title}.');
  }

  /// Szerverszámok a szóló szám után (ha nincs sor, lejátszás).
  void playNext(List<api.Track> tracks) {
    if (tracks.isEmpty) return;
    if (_toRemote(api.ConnectCommand.playNext([for (final t in tracks) t.id]))) {
      _notify(tracks.length == 1 ? '1 szám következik.' : '${tracks.length} szám következik.');
      return;
    }
    if (!state.hasQueue || state.index == null || state.state == PlaybackState.ended || state.state == PlaybackState.stopped) {
      playTracks(tracks);
      return;
    }
    final items = _serverItems(tracks);
    _ordered = _ordered == null ? null : [...items, ..._ordered!];
    _setUpcoming([...items, ...state.upcoming]);
    _notify(items.length == 1 ? '1 szám következik.' : '${items.length} szám következik.');
  }

  /// Egy „következő” elem eltávolítása (a sorbeli helye alapján). Visszaadja a korábbi
  /// „Következik”-et a visszavonáshoz.
  List<QueueItem> removeAt(int queueIndex) {
    final before = state.upcoming;
    if (_toRemote(api.ConnectCommand.remove(queueIndex))) return before;
    final i = queueIndex - state.upcomingStart;
    if (i < 0 || i >= before.length) return before;
    final removed = before[i];
    _ordered?.remove(removed);
    _setUpcoming([...before]..removeAt(i));
    return before;
  }

  /// Egy „következő” elem áthelyezése a „Következik”-en belül ([from] és [to]: a listabeli
  /// helyek, a [to] az eltávolítás utáni lista szerint).
  void moveUpcoming(int from, int to) {
    if (_toRemote(api.ConnectCommand.move(from, to))) return;
    final list = [...state.upcoming];
    if (from < 0 || from >= list.length) return;
    final item = list.removeAt(from);
    list.insert(to.clamp(0, list.length), item);
    _setUpcoming(list);
  }

  /// A „Következik” ürítése; a szóló szám szól tovább. Visszaadja az eltávolítottakat.
  List<QueueItem> clearUpcoming() {
    final before = state.upcoming;
    if (_toRemote(const api.ConnectCommand.clear())) return before;
    _ordered = null;
    _setUpcoming(const []);
    return before;
  }

  /// A „Következik” visszaállítása (visszavonás).
  /// (Távoli módban nem érhető el: a sort a lejátszó eszköz kezeli.)
  void restoreUpcoming(List<QueueItem> items) => _setUpcoming(items);

  /// Véletlen sorrend be/ki. Bekapcsoláskor a „Következik” keveredik, kikapcsoláskor
  /// visszaáll az eredeti sorrendje (az azóta hozzáadottak a végén maradnak).
  void setShuffle(bool on) {
    if (on == state.shuffle) return;
    if (_toRemote(api.ConnectCommand.shuffle(on))) return;
    final upcoming = state.upcoming;
    if (on) {
      _ordered = upcoming;
      state = state.copyWith(shuffle: true);
      if (upcoming.length > 1) _setUpcoming([...upcoming]..shuffle(_random));
    } else {
      final ordered = _ordered;
      _ordered = null;
      state = state.copyWith(shuffle: false);
      if (ordered != null) {
        final rest = [...upcoming];
        final back = <QueueItem>[];
        for (final q in ordered) {
          if (rest.remove(q)) back.add(q);
        }
        _setUpcoming([...back, ...rest]);
      }
    }
  }

  void _setUpcoming(List<QueueItem> upcoming) {
    if (state.remote != null) return;
    final engine = _engine;
    final index = state.index;
    if (engine == null || index == null) return;
    engine.setUpcoming(index, [for (final q in upcoming) q.location]);
    state = state.copyWith(queue: [...state.queue.take(index + 1), ...upcoming]);
    _refreshAutomix();
  }

  /// Szerverszámok a sor végére (ha nincs sor, lejátszás).
  void appendTracks(List<api.Track> tracks) {
    if (tracks.isEmpty) return;
    if (_toRemote(api.ConnectCommand.append([for (final t in tracks) t.id]))) {
      _notify(tracks.length == 1 ? '1 szám a sor végére került.' : '${tracks.length} szám a sor végére került.');
      return;
    }
    if (!state.hasQueue) {
      playTracks(tracks);
      return;
    }
    _append(_serverItems(tracks));
  }

  List<QueueItem> _serverItems(List<api.Track> tracks) {
    final session = ref.read(sessionProvider).value;
    if (session is! LoggedIn) return const [];
    final client = session.client;
    final format = ref.read(streamFormatProvider)(client.baseUrl);
    return [for (final t in tracks) QueueItem.server(client.streamUri(t.id, format: format).toString(), t)];
  }

  List<QueueItem> _suggestionItems(List<api.Suggestion> list) {
    final session = ref.read(sessionProvider).value;
    if (session is! LoggedIn) return const [];
    final client = session.client;
    final format = ref.read(streamFormatProvider)(client.baseUrl);
    return [for (final s in list) QueueItem.server(client.streamUri(s.track.id, format: format).toString(), s.track, suggestion: s)];
  }

  /// Be van-e kapcsolva az automatikus folytatás. (A beállítások tárolója nélkül – pl.
  /// tesztben – ki.)
  bool _autoContinueOn() {
    try {
      return ref.read(autoContinueProvider);
    } catch (_) {
      return false;
    }
  }

  /// Ha a sor a végéhez közeledik, hasonló számokat kér a szervertől a végére: rádiónál
  /// mindig, különben ha az automatikus folytatás be van kapcsolva.
  void _maybeContinue() {
    final s = state;
    if (s.remote != null || _continuing || s.index == null || s.upcoming.length > 2 || _continueExhausted == _generation) return;
    if (!(s.from?.isRadio ?? false) && !_autoContinueOn()) return;
    final session = ref.read(sessionProvider).value;
    if (session is! LoggedIn || session.offline) return;
    final ids = [for (final q in s.queue) ?q.libraryTrackId];
    if (ids.isEmpty) return;
    final generation = _generation;
    _continuing = true;
    final recent = ids.sublist(math.max(0, ids.length - 5));
    final exclude = ids.sublist(math.max(0, ids.length - 500)).toSet().toList();
    session.client.continueQueue(recent, exclude: exclude, limit: 10).then((list) {
      if (generation != _generation) return;
      if (list.isEmpty) {
        _continueExhausted = generation;
        return;
      }
      final items = _suggestionItems(list);
      final engine = _engine;
      if (engine == null || items.isEmpty) return;
      _ordered = _ordered == null ? null : [..._ordered!, ...items];
      engine.append([for (final q in items) q.location]);
      state = state.copyWith(queue: [...state.queue, ...items]);
      _refreshAutomix();
    }, onError: (Object e) {
      // Elemzetlen kiindulás vagy hálózati hiba: ennél a sornál nem próbálja újra.
      if (generation == _generation) _continueExhausted = generation;
    }).whenComplete(() => _continuing = false);
  }

  void _load(List<QueueItem> items, int start, {required PlayingFrom? from}) {
    final engine = _engine;
    if (engine == null || items.isEmpty) return;
    _reported.clear();
    _generation++;
    if (state.shuffle) {
      // Keverve: a választott szám szól először, utána a többi véletlen sorrendben.
      final first = items[start];
      final rest = [...items]..removeAt(start);
      _ordered = rest;
      items = [first, ...([...rest]..shuffle(_random))];
      start = 0;
    } else {
      _ordered = null;
    }
    engine.load([for (final q in items) q.location], start: start);
    _await();
    state = state.copyWith(
      queue: items,
      index: () => start,
      position: Duration.zero,
      source: () => null,
      verdict: () => null,
      outputError: () => null,
      from: () => from,
      automix: state.automix.withActive(null),
    );
    _maybeContinue();
    _refreshAutomix();
  }

  void _append(List<QueueItem> items) {
    final engine = _engine;
    if (engine == null || items.isEmpty) return;
    _ordered = _ordered == null ? null : [..._ordered!, ...items];
    engine.append([for (final q in items) q.location]);
    state = state.copyWith(queue: [...state.queue, ...items]);
    _notify(items.length == 1 ? '1 szám a sor végére került.' : '${items.length} szám a sor végére került.');
    _refreshAutomix();
  }

  /// Az Automix beállításai (beállítások nélkül – tesztben – kikapcsolva).
  AutomixSettings _automixSettings() {
    try {
      return ref.read(automixSettingsProvider);
    } catch (_) {
      return const AutomixSettings();
    }
  }

  /// Az átmenetek frissítése a szerver terve szerint: a szóló számtól a következő 30-ig.
  /// Kikapcsolt Automixnél a motor üres listát kap (minden váltás bit-perfect).
  void _refreshAutomix() {
    final engine = _engine;
    if (engine == null || state.remote != null) return;
    final settings = _automixSettings();
    if (!settings.on) {
      if (_transitionsSet) {
        engine.setTransitions(const []);
        _transitionsSet = false;
      }
      if (state.automix.steps.isNotEmpty) state = state.copyWith(automix: AutomixView(active: state.automix.active));
      return;
    }
    if (_planning) {
      _planDirty = true;
      return;
    }
    final session = ref.read(sessionProvider).value;
    if (session is! LoggedIn || session.offline) return;
    final s = state;
    final start = s.index ?? 0;
    if (start >= s.queue.length) return;
    final ids = [for (final q in s.queue.sublist(start, math.min(start + 31, s.queue.length))) ?q.libraryTrackId];
    if (ids.length < 2) return;
    _planning = true;
    session.client.automixPlan(ids, length: settings.length.toDouble()).then((plan) {
      if (_automixSettings().on) _applyAutomix(plan);
    }, onError: (Object e) {
      // Hálózati hiba: marad a hézagmentes váltás; a következő változásnál újra próbálja.
    }).whenComplete(() {
      _planning = false;
      if (_planDirty) {
        _planDirty = false;
        _refreshAutomix();
      }
    });
  }

  void _applyAutomix(api.AutomixPlan plan) {
    final engine = _engine;
    if (engine == null) return;
    final steps = {for (final st in plan.steps) (st.from, st.to): st};
    final q = state.queue;
    final transitions = <AutomixTransition>[];
    for (var i = 0; i + 1 < q.length; i++) {
      final (a, b) = (q[i].track, q[i + 1].track);
      final st = a == null || b == null ? null : steps[(a.id, b.id)];
      if (st == null || !st.kind.mixes || st.outAt == null) continue;
      transitions.add(AutomixTransition(
        from: q[i].location,
        to: q[i + 1].location,
        outAt: st.outAt!,
        inAt: st.inAt ?? 0,
        length: st.length ?? plan.length,
        fromBpm: st.syncBpm != null ? st.fromBpm : null,
        toBpm: st.syncBpm,
      ));
    }
    engine.setTransitions(transitions);
    _transitionsSet = true;
    state = state.copyWith(
      automix: AutomixView(
        steps: steps,
        tempoMatch: plan.tempoMatch,
        keyMatch: plan.keyMatch,
        skipAlbums: plan.skipAlbums,
        active: state.automix.active,
      ),
    );
  }

  /// „Átmenet kihagyása”: a kimenő szám azonnal elhallgat, a bejövő onnan szól tovább.
  void skipTransition() {
    if (state.automix.active == null) return;
    _engine?.seek(state.position);
  }

  /// Egy szerverszám „meghallgatva”, ha legalább a fele (de 30 mp-nél nem több) szólt.
  /// Utána a kezdőlap (a „Folytasd” és a „Nemrég hallgatott”) magától frissül.
  void _maybeReport(int index) {
    if (_reported.contains(index) || index >= state.queue.length) return;
    final track = state.queue[index].track;
    if (track == null || state.queue[index].isVideo) return;
    final total = track.duration ?? state.duration;
    var threshold = const Duration(seconds: 30);
    if (total != null && total ~/ 2 < threshold) threshold = total ~/ 2;
    if (state.position < threshold) return;
    _reported.add(index);
    final session = ref.read(sessionProvider).value;
    if (session is! LoggedIn) return;
    unawaited(session.client.reportPlay(track.id, playedMs: state.position.inMilliseconds).then((_) {
      if (ref.mounted) ref.invalidate(homeProvider);
    }, onError: (_) {}));
  }

  void togglePlay() {
    final s = state;
    if (s.remote != null) {
      if (s.state == PlaybackState.stopped && s.hasQueue) {
        _toRemote(api.ConnectCommand.jump(s.index ?? 0));
      } else {
        _toRemote(s.playing ? const api.ConnectCommand.pause() : const api.ConnectCommand.play());
      }
      return;
    }
    if (s.state == PlaybackState.ended || s.state == PlaybackState.stopped) {
      if (s.hasQueue) _engine?.jump(s.state == PlaybackState.ended ? 0 : s.index ?? 0);
      return;
    }
    if (s.outputError != null) {
      _engine?.play();
      return;
    }
    _engine?.togglePause();
  }

  /// Indítás (ha szünetel vagy véget ért); a médiagombokhoz és az értesítéshez.
  void play() {
    if (!state.playing) togglePlay();
  }

  /// Szünet (ha szól); pl. hívás, vagy kihúzott fejhallgató.
  void pause() {
    if (!state.playing || _toRemote(const api.ConnectCommand.pause())) return;
    _engine?.pause();
  }

  /// Következő szám. Ha a szóló szám javaslat volt és az első 30 másodpercben ugrotta át, a
  /// szerver enyhe negatív jelként megjegyzi.
  void next() {
    if (_toRemote(const api.ConnectCommand.next())) return;
    final current = state.current;
    final track = current?.track;
    final s = current?.suggestion;
    if (track != null && s != null && !s.reasons.contains('seed') && state.position < const Duration(seconds: 30)) {
      final session = ref.read(sessionProvider).value;
      if (session is LoggedIn) unawaited(session.client.reportSkip(track.id).then((_) {}, onError: (_) {}));
    }
    _await();
    _engine?.next();
  }
  /// Mindig az előző számra lép, egy kattintással (a motor magától 3 mp után csak a szám elejére
  /// ugrana, és a második kattintás lapozna). Az első számnál az elejére ugrik.
  void previous() {
    if (_toRemote(const api.ConnectCommand.previous())) return;
    _await();
    final i = state.index;
    if (i != null && i > 0 && state.position > const Duration(seconds: 3)) {
      _engine?.jump(i - 1);
      return;
    }
    _engine?.previous();
  }

  void jump(int index) {
    if (_toRemote(api.ConnectCommand.jump(index))) return;
    _await();
    _engine?.jump(index);
  }

  void stop() {
    if (!_toRemote(const api.ConnectCommand.stop())) _engine?.stop();
  }

  void seek(Duration position) {
    state = state.copyWith(position: position);
    if (_toRemote(api.ConnectCommand.seek(position))) {
      // Az új pozíciótól számol tovább, amíg a lejátszó eszköz jelenti.
      final m = _mirror;
      final st = m?.state;
      if (m != null && st != null) {
        _mirror = RemoteMirror(
          device: m.device,
          queue: m.queue,
          revision: m.revision,
          receivedAt: DateTime.now(),
          state: api.RemotePlayerState(
            revision: st.revision,
            index: st.index,
            position: position,
            playing: st.playing,
            shuffle: st.shuffle,
            automix: st.automix,
            automixLength: st.automixLength,
            format: st.format,
          ),
        );
      }
      return;
    }
    _await(seek: true);
    _engine?.seek(position);
  }

  void seekRelative(Duration delta) {
    if (state.remote != null) {
      final to = state.position + delta;
      seek(to < Duration.zero ? Duration.zero : to);
      return;
    }
    _await();
    _engine?.seekRelative(delta);
  }

  // ---- Vela Connect ----

  /// A Connect vezérlője (a távoli módhoz és az átadáshoz).
  void attachRemote(RemoteControl? control) => _remote = control;

  /// Értesítés a felületnek (a Connect üzeneteihez).
  void announce(String text) => _notify(text);

  /// Távoli mód: a lejátszó a [mirror] eszköz sorát és állapotát mutatja, a parancsok oda
  /// mennek. `null`: vissza a helyi lejátszóhoz (üres sorral; a helyi motor áll).
  void showRemote(RemoteMirror? mirror) {
    _mirror = mirror;
    if (mirror == null) {
      _remoteTicker?.cancel();
      _remoteTicker = null;
      if (state.remote != null) state = PlayerViewState(device: state.device, deviceOpen: state.deviceOpen, notice: state.notice);
      return;
    }
    if (state.remote == null) {
      // Távoli módba váltáskor a helyi lejátszás leáll.
      _engine?.stop();
      _reported.clear();
      _generation++;
    }
    _applyMirror();
    if (mirror.state?.playing ?? false) {
      _remoteTicker ??= Timer.periodic(const Duration(milliseconds: 250), (_) => _applyMirror());
    } else {
      _remoteTicker?.cancel();
      _remoteTicker = null;
    }
  }

  void _applyMirror() {
    final m = _mirror;
    if (m == null) return;
    final st = m.state;
    final items = [
      for (final (i, q) in m.queue.indexed)
        q.track != null ? QueueItem.server('vela-connect:${m.device.id}/$i', q.track!) : QueueItem.file(q.name ?? ''),
    ];
    final i = st?.index;
    final index = st != null && st.revision == m.revision && i != null && i < items.length ? i : null;
    var position = st?.position ?? Duration.zero;
    if (st != null && st.playing && index != null) {
      position += DateTime.now().difference(m.receivedAt);
      final length = items[index].track?.duration;
      if (length != null && position > length) position = length;
    }
    state = PlayerViewState(
      queue: items,
      index: index,
      state: st == null || index == null ? PlaybackState.stopped : (st.playing ? PlaybackState.playing : PlaybackState.paused),
      position: position,
      device: state.device,
      deviceOpen: state.deviceOpen,
      notice: state.notice,
      shuffle: st?.shuffle ?? false,
      remote: RemotePlayback(
        device: m.device.id,
        name: m.device.name,
        platform: m.device.platform,
        output: m.device.output,
        format: st?.format,
        automix: st?.automix ?? false,
        automixLength: st?.automixLength ?? 8,
      ),
    );
  }

  /// Távoli módban a parancs a lejátszó eszközre megy; igaz, ha oda ment.
  bool _toRemote(api.ConnectCommand command) {
    if (state.remote == null) return false;
    _remote?.send(command);
    return true;
  }

  /// Átvétel egy másik eszközről: a sor itt folytatódik ugyanonnan, ugyanazzal a keveréssel.
  void takeOver(api.TakeoverReceived t) {
    showRemote(null);
    if (t.tracks.isEmpty) return;
    // A sor már a lejátszó sorrendjében jön: itt nem keveredik újra.
    state = state.copyWith(shuffle: false);
    playTracks(t.tracks, start: t.index);
    if (t.shuffle) state = state.copyWith(shuffle: true);
    if (t.position > const Duration(seconds: 1)) seek(t.position);
    if (!t.playing) _engine?.pause();
    _setAutomixLocal(t.automix, t.automixLength);
  }

  /// Parancs egy másik eszközről (ez az eszköz szól).
  void applyRemoteCommand(api.ConnectCommand c, List<api.Track> tracks) {
    if (state.remote != null) return;
    switch (c.action) {
      case 'play':
        play();
      case 'pause':
        pause();
      case 'stop':
        stop();
      case 'next':
        next();
      case 'previous':
        previous();
      case 'jump' when c.index != null:
        jump(c.index!);
      case 'seek' when c.position != null:
        seek(c.position!);
      case 'load':
        playTracks(tracks, start: c.start ?? 0);
      case 'append':
        appendTracks(tracks);
      case 'playNext':
        playNext(tracks);
      case 'move' when c.from != null && c.to != null:
        moveUpcoming(c.from!, c.to!);
      case 'remove' when c.index != null:
        removeAt(c.index!);
      case 'clear':
        clearUpcoming();
      case 'shuffle' when c.on != null:
        setShuffle(c.on!);
      case 'automix':
        _setAutomixLocal(c.on, c.length);
    }
  }

  /// Automix be/ki és az átmenet hossza: távoli módban a lejátszó eszközön, különben itt.
  void setAutomix({bool? on, int? length}) {
    final r = state.remote;
    if (r != null) {
      _toRemote(api.ConnectCommand.automix(on ?? r.automix, length: length?.toDouble() ?? r.automixLength));
      return;
    }
    _setAutomixLocal(on, length?.toDouble());
  }

  void _setAutomixLocal(bool? on, double? length) {
    try {
      final n = ref.read(automixSettingsProvider.notifier);
      if (length != null) unawaited(n.setLength(length.round()));
      if (on != null) unawaited(n.setOn(on));
    } catch (_) {
      // Beállítások nélkül (tesztben) nincs Automix.
    }
  }

  static Duration _dur(double secs) => Duration(microseconds: (secs * 1e6).round());

  static String _name(String path) => path.split(RegExp(r'[\\/]')).last;
}

/// A videó hangsávja a lejátszó felületének „számként” (cím, előadó, poszter, a hang formátuma).
/// Az azonosítója negatív, hogy ne keveredjen a zenetár számaival.
api.Track videoTrack(api.Video v) {
  final rate = v.audioRate ?? 48000;
  final bits = v.audioBits;
  return api.Track(
    id: -v.id,
    title: v.title,
    artist: v.artist,
    artistId: v.artistId,
    year: v.year,
    durationMs: v.durationMs,
    format: v.audioLabel ?? 'Videó',
    quality: rate > 48000 || (bits ?? 16) > 16 ? api.Quality.hires : api.Quality.cd,
    codec: (v.audioCodec ?? 'flac').toUpperCase(),
    sampleRate: rate,
    bits: bits,
    channels: v.audioChannels ?? 2,
    dsd: false,
    fileSize: 0,
    fileName: v.title,
    albumId: 0,
    versionId: 0,
    albumTitle: v.isConcert ? 'Koncertfelvétel' : 'Videoklip',
    albumArtist: v.artist ?? '',
    cover: v.poster,
  );
}
