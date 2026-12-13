import 'dart:async';
import 'dart:io';

import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:vela_ui/vela_ui.dart';

import '../server/covers.dart';
import '../settings.dart';

/// A legutóbb látott borítók (a kezdőlapról), az indítóképernyő rácsához.
const splashCoversKey = 'splash.covers';

/// Indítás (X3): a Vela jel, mögötte a gyorsítótárban lévő borítók villannak fel egymás után;
/// alatta „Zenetár betöltése”. Borítók nélkül csak a csempék lélegeznek.
class SplashScreen extends ConsumerStatefulWidget {
  const SplashScreen({super.key});

  @override
  ConsumerState<SplashScreen> createState() => _SplashScreenState();
}

class _SplashScreenState extends ConsumerState<SplashScreen> with SingleTickerProviderStateMixin {
  late final _c = AnimationController(vsync: this, duration: const Duration(milliseconds: 2400));

  @override
  void initState() {
    super.initState();
    if (!WidgetsBinding.instance.platformDispatcher.accessibilityFeatures.disableAnimations) _c.repeat();
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final dir = ref.watch(coverCacheDirProvider).value;
    final ids = ref.watch(preferencesProvider).getStringList(splashCoversKey) ?? const [];
    final images = <ImageProvider?>[
      for (final id in ids)
        if (dir != null && File('${dir.path}${Platform.pathSeparator}$id-256.img').existsSync())
          FileImage(File('${dir.path}${Platform.pathSeparator}$id-256.img'))
        else
          null,
    ].whereType<ImageProvider>().toList();

    return ColoredBox(
      color: const Color(0xFF08080A),
      child: Stack(
        fit: StackFit.expand,
        children: [
          LayoutBuilder(builder: (context, box) {
            const tile = 168.0;
            final cols = (box.maxWidth / tile).ceil() + 1;
            final rows = (box.maxHeight / tile).ceil() + 1;
            return AnimatedBuilder(
              animation: _c,
              builder: (context, _) => Stack(children: [
                for (var r = 0; r < rows; r++)
                  for (var col = 0; col < cols; col++)
                    Positioned(
                      left: col * tile - tile / 3,
                      top: r * tile - tile / 3,
                      width: tile - 8,
                      height: tile - 8,
                      child: _Tile(
                        image: images.isEmpty ? null : images[(r * cols + col) % images.length],
                        glow: _glow(r * cols + col, cols * rows),
                      ),
                    ),
              ]),
            );
          }),
          // Középen sötétebb, hogy a jel kiemelkedjen.
          const DecoratedBox(
            decoration: BoxDecoration(
              gradient: RadialGradient(radius: 0.75, colors: [Color(0xE608080A), Color(0x8008080A), Color(0x4008080A)], stops: [0, 0.6, 1]),
            ),
          ),
          Center(
            child: Column(mainAxisSize: MainAxisSize.min, children: [
              const VelaMark(height: 64),
              const SizedBox(height: VelaSpace.s3),
              VelaWordmark(height: 30, color: c.textPrimary),
            ]),
          ),
          Positioned(
            left: 0,
            right: 0,
            bottom: 28,
            child: Text('ZENETÁR BETÖLTÉSE', textAlign: TextAlign.center, style: VelaTypography.labelCaps.copyWith(color: c.textMuted)),
          ),
        ],
      ),
    );
  }

  /// A csempe fénye: egymás után, kicsit szórva villannak fel.
  double _glow(int i, int n) {
    final phase = ((i * 7) % 13) / 13;
    final t = (_c.value - phase) % 1.0;
    return t < 0.25 ? (t < 0.1 ? t / 0.1 : 1 - (t - 0.1) / 0.15) : 0;
  }
}

class _Tile extends StatelessWidget {
  const _Tile({required this.image, required this.glow});
  final ImageProvider? image;
  final double glow;

  @override
  Widget build(BuildContext context) {
    final opacity = 0.16 + 0.5 * glow;
    return Opacity(
      opacity: opacity.clamp(0.0, 1.0),
      child: Container(
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(VelaRadius.card),
          color: const Color(0xFF15161B),
          image: image == null ? null : DecorationImage(image: image!, fit: BoxFit.cover),
        ),
      ),
    );
  }
}

/// A kezdőlap borítóit elmenti a következő indításhoz.
void rememberSplashCovers(SharedPreferencesWithCache prefs, Iterable<String?> ids) {
  final list = ids.whereType<String>().toSet().take(24).toList();
  if (list.isEmpty) return;
  unawaited(prefs.setStringList(splashCoversKey, list));
}
