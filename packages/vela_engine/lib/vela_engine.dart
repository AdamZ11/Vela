/// A Vela hangmotor Dart-kötése: lejátszó, események, fájlok és címkék, magyar feliratok.
///
/// Indulás: `await initVelaEngine();`, utána [RustPlaybackEngine.open].
library;

export 'src/engine.dart';
export 'src/events.dart';
export 'src/labels.dart';
export 'src/rust/api/discovery.dart' show FoundServer, discoverServers;
export 'src/rust/api/library.dart' show AudioDevice, DacInfoRow, DeviceProfile, SourceFormat, TrackMeta, setUsbDirect;
export 'src/rust/api/player.dart' show AutomixTransition, OutputFormat, PathVerdict, PlaybackState;
