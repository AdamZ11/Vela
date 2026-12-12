import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:vela_api/vela_api.dart' as api;
import 'package:vela_engine/vela_engine.dart';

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

/// Egy szám a sorban: helyi fájl, vagy a szerver száma (ekkor a [location] a stream címe).
@immutable
final class QueueItem {
  const QueueItem.file(this.location)
      : track = null,
        suggestion = null;
  const QueueItem.server(this.location, api.Track this.track, {this.suggestion});

  final String location;
  final api.Track? track;

  /// Az ajánló tette a sorba (rádió, mix, automatikus folytatás): miért, milyen tempó, hangnem.
  final api.Suggestion? suggestion;

  bool get isServer => track != null;
  bool get suggested => suggestion != null;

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
    final (x, y) = (a.track?.id, b.track?.id);
    return x == null || y == null ? null : steps[(x, y)];
  }

  AutomixView withActive(ActiveTransition? active) =>
      AutomixView(steps: steps, tempoMatch: tempoMatch, keyMatch: keyMatch, skipAlbums: skipAlbums, active: active);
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
    return secs == null ? null : Duration(microseconds: (secs * 1e6).round());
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

  @override
  PlayerViewState build() {
    ref.onDispose(_closeEngine);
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
        state = state.copyWith(index: () => e.index, position: _dur(e.secs));
      case PositionChanged():
        state = state.copyWith(index: () => e.index, position: _dur(e.secs));
        _maybeReport(e.index);
      case StateChanged():
        state = state.copyWith(state: e.state, outputError: e.state == PlaybackState.playing ? () => null : null);
      case DeviceOpened():
        state = state.copyWith(device: () => e.device, output: () => e.output, deviceOpen: true, outputError: () => null);
      case DeviceReleased():
        state = state.copyWith(deviceOpen: false);
      case TrackFailed():
        final item = e.index < state.queue.length ? state.queue[e.index] : null;
        _notify('Nem játszható: ${item?.track?.title ?? _name(e.path)} – ${e.message}');
      case OutputFailed():
        state = state.copyWith(outputError: () => e.message, deviceOpen: false);
    }
  }

  void _notify(String text) => state = state.copyWith(notice: Notice(++_noticeId, text));

  /// Fájlok és mappák megnyitása: új sor (és lejátszás), vagy [append] esetén a sor végére.
  Future<void> openPaths(List<String> paths, {bool append = false}) async {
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
    if (shuffle) {
      state = state.copyWith(shuffle: true);
      start = _random.nextInt(tracks.length);
    }
    _load(_serverItems(tracks), start.clamp(0, tracks.length - 1), from: from);
  }

  /// Az ajánló számainak lejátszása (rádió, napi mix, hangulat-mix): új sor, a számok mellett
  /// a javaslat okaival.
  void playSuggestions(List<api.Suggestion> list, {int start = 0, PlayingFrom? from}) {
    if (list.isEmpty) return;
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
    final list = [...state.upcoming];
    if (from < 0 || from >= list.length) return;
    final item = list.removeAt(from);
    list.insert(to.clamp(0, list.length), item);
    _setUpcoming(list);
  }

  /// A „Következik” ürítése; a szóló szám szól tovább. Visszaadja az eltávolítottakat.
  List<QueueItem> clearUpcoming() {
    final before = state.upcoming;
    _ordered = null;
    _setUpcoming(const []);
    return before;
  }

  /// A „Következik” visszaállítása (visszavonás).
  void restoreUpcoming(List<QueueItem> items) => _setUpcoming(items);

  /// Véletlen sorrend be/ki. Bekapcsoláskor a „Következik” keveredik, kikapcsoláskor
  /// visszaáll az eredeti sorrendje (az azóta hozzáadottak a végén maradnak).
  void setShuffle(bool on) {
    if (on == state.shuffle) return;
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
    if (_continuing || s.index == null || s.upcoming.length > 2 || _continueExhausted == _generation) return;
    if (!(s.from?.isRadio ?? false) && !_autoContinueOn()) return;
    final session = ref.read(sessionProvider).value;
    if (session is! LoggedIn || session.offline) return;
    final ids = [for (final q in s.queue) if (q.track != null) q.track!.id];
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
    if (engine == null) return;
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
    final ids = [for (final q in s.queue.sublist(start, math.min(start + 31, s.queue.length))) if (q.track != null) q.track!.id];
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
  void _maybeReport(int index) {
    if (_reported.contains(index) || index >= state.queue.length) return;
    final track = state.queue[index].track;
    if (track == null) return;
    final total = track.duration ?? state.duration;
    var threshold = const Duration(seconds: 30);
    if (total != null && total ~/ 2 < threshold) threshold = total ~/ 2;
    if (state.position < threshold) return;
    _reported.add(index);
    final session = ref.read(sessionProvider).value;
    if (session is! LoggedIn) return;
    unawaited(session.client.reportPlay(track.id, playedMs: state.position.inMilliseconds).then((_) {}, onError: (_) {}));
  }

  void togglePlay() {
    final s = state;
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
    if (state.playing) _engine?.pause();
  }

  /// Következő szám. Ha a szóló szám javaslat volt és az első 30 másodpercben ugrotta át, a
  /// szerver enyhe negatív jelként megjegyzi.
  void next() {
    final current = state.current;
    final track = current?.track;
    final s = current?.suggestion;
    if (track != null && s != null && !s.reasons.contains('seed') && state.position < const Duration(seconds: 30)) {
      final session = ref.read(sessionProvider).value;
      if (session is LoggedIn) unawaited(session.client.reportSkip(track.id).then((_) {}, onError: (_) {}));
    }
    _engine?.next();
  }
  void previous() => _engine?.previous();
  void jump(int index) => _engine?.jump(index);
  void stop() => _engine?.stop();

  void seek(Duration position) {
    state = state.copyWith(position: position);
    _engine?.seek(position);
  }

  void seekRelative(Duration delta) => _engine?.seekRelative(delta);

  static Duration _dur(double secs) => Duration(microseconds: (secs * 1e6).round());

  static String _name(String path) => path.split(RegExp(r'[\\/]')).last;
}
