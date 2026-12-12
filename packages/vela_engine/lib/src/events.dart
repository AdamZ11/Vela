import 'rust/api/library.dart';
import 'rust/api/player.dart';

/// A lejátszó eseményei, Dart-barát formában (`switch`-csel kezelhető).
sealed class EngineEvent {
  const EngineEvent();

  /// A Rust oldali, lapos eseményből.
  factory EngineEvent.fromRust(PlayerEvent e) => switch (e.kind) {
        PlayerEventKind.trackStarted => TrackStarted(
            index: e.index!,
            path: e.path!,
            source: e.source!,
            output: e.output!,
            verdict: e.verdict!,
          ),
        PlayerEventKind.seeked => Seeked(index: e.index!, secs: e.secs!),
        PlayerEventKind.position => PositionChanged(index: e.index!, secs: e.secs!),
        PlayerEventKind.state => StateChanged(e.state!),
        PlayerEventKind.deviceOpened => DeviceOpened(device: e.device!, output: e.output!),
        PlayerEventKind.deviceReleased => const DeviceReleased(),
        PlayerEventKind.trackError => TrackFailed(index: e.index!, path: e.path!, message: e.message!),
        PlayerEventKind.outputError => OutputFailed(e.message!),
        PlayerEventKind.transition => TransitionStarted(from: e.from, to: e.index!, secs: e.secs!),
        PlayerEventKind.pathChanged => PathChanged(index: e.index!, verdict: e.verdict!),
      };
}

/// Elkezdődött egy szám: a DAC-on ekkor szólal meg.
final class TrackStarted extends EngineEvent {
  const TrackStarted({
    required this.index,
    required this.path,
    required this.source,
    required this.output,
    required this.verdict,
  });

  /// Helye a sorban.
  final int index;
  final String path;
  final SourceFormat source;
  final OutputFormat output;
  final PathVerdict verdict;
}

/// Ugrás a szóló számon belül (tekerés): a szám és a jelút nem változott.
final class Seeked extends EngineEvent {
  const Seeked({required this.index, required this.secs});
  final int index;
  final double secs;
}

/// Lejátszási pozíció a szóló számban.
final class PositionChanged extends EngineEvent {
  const PositionChanged({required this.index, required this.secs});
  final int index;
  final double secs;
}

final class StateChanged extends EngineEvent {
  const StateChanged(this.state);
  final PlaybackState state;
}

/// A kimenet (DAC) megnyílt ebben a formátumban.
final class DeviceOpened extends EngineEvent {
  const DeviceOpened({required this.device, required this.output});
  final String device;
  final OutputFormat output;
}

/// A kimenet elengedve (szünet után a beállított idővel).
final class DeviceReleased extends EngineEvent {
  const DeviceReleased();
}

/// Egy szám nem játszható; a lejátszó a következővel folytatja.
final class TrackFailed extends EngineEvent {
  const TrackFailed({required this.index, required this.path, required this.message});
  final int index;
  final String path;
  final String message;
}

/// Automix-átmenet kezdődött: a [from] szám a következő [secs] másodpercben elhalkul, a [to]
/// szám már szól (a rá vonatkozó [TrackStarted] közvetlenül utána jön).
final class TransitionStarted extends EngineEvent {
  const TransitionStarted({required this.from, required this.to, required this.secs});
  final int? from;
  final int to;
  final double secs;
}

/// Megváltozott a szóló szám jelútja (pl. véget ért az átmenet, újra bit-perfect).
final class PathChanged extends EngineEvent {
  const PathChanged({required this.index, required this.verdict});
  final int index;
  final PathVerdict verdict;
}

/// A kimenet hibája (pl. kihúzták a DAC-ot); a lejátszó szünetel.
final class OutputFailed extends EngineEvent {
  const OutputFailed(this.message);
  final String message;
}
