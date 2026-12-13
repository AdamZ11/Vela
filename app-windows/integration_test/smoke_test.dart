// Kézi füstteszt a valódi motorral és valódi fájlokkal (a repóban nincs zene, ezért
// alapból kimarad). Futtatás, pl. a néma S/PDIF kimenettel:
//
//   flutter test integration_test -d windows `
//     --dart-define=VELA_SMOKE_FILES="E:\Zenetár\album" `
//     --dart-define=VELA_SMOKE_DEVICE=S/PDIF `
//     --dart-define=VELA_SMOKE_SHOT="C:\temp\vela.png"
//
// Megnyitja a fájlokat, megvárja, hogy megszólaljon, tekerés után ellenőrzi a pozíciót,
// és ha kérted, képernyőképet ment a „Most szól” képernyőről.

import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela/src/now_playing/now_playing_page.dart';
import 'package:vela/src/player_controller.dart';
import 'package:vela/src/server/session.dart';
import 'package:vela/src/settings.dart';
import 'package:vela_engine/vela_engine.dart';
import 'package:vela_ui/vela_ui.dart';

const files = String.fromEnvironment('VELA_SMOKE_FILES');
const device = String.fromEnvironment('VELA_SMOKE_DEVICE');
const shot = String.fromEnvironment('VELA_SMOKE_SHOT');

class _NoSession extends SessionController {
  @override
  Future<SessionState> build() async => const LoggedOut();
}

class _Settings extends OutputSettingsNotifier {
  @override
  OutputSettings build() => OutputSettings(deviceId: device.isEmpty ? null : device);
}

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  testWidgets('valódi motor: megnyitás, lejátszás, tekerés', (tester) async {
    await initVelaEngine();
    final container = ProviderContainer(overrides: [
      outputSettingsProvider.overrideWith(_Settings.new),
      sessionProvider.overrideWith(_NoSession.new),
    ]);
    addTearDown(container.dispose);
    final boundary = GlobalKey();
    await tester.pumpWidget(RepaintBoundary(
      key: boundary,
      child: UncontrolledProviderScope(
        container: container,
        child: MaterialApp(theme: VelaTheme.dark(), home: const NowPlayingPage()),
      ),
    ));

    await container.read(playerProvider.notifier).openPaths(files.split(';'));
    Future<void> until(String what, bool Function(PlayerViewState) ok) async {
      final end = DateTime.now().add(const Duration(seconds: 15));
      while (!ok(container.read(playerProvider))) {
        if (DateTime.now().isAfter(end)) fail('nem történt meg: $what (${container.read(playerProvider).state})');
        await tester.pump(const Duration(milliseconds: 100));
      }
    }

    await until('megszólal', (s) => s.verdict != null && s.position > const Duration(milliseconds: 500));
    final s = container.read(playerProvider);
    expect(s.outputError, isNull);
    expect(s.verdict!.bitPerfect, isTrue, reason: s.verdict!.chipText);

    container.read(playerProvider.notifier).seek(const Duration(seconds: 20));
    await until('tekerés', (s) => s.position >= const Duration(seconds: 20));
    await tester.pump(const Duration(seconds: 2));

    if (shot.isNotEmpty) {
      final render = boundary.currentContext!.findRenderObject()! as RenderRepaintBoundary;
      final image = await render.toImage();
      final png = await image.toByteData(format: ui.ImageByteFormat.png);
      await File(shot).writeAsBytes(png!.buffer.asUint8List());
    }
    container.read(playerProvider.notifier).stop();
    await tester.pump(const Duration(milliseconds: 500));
  }, skip: files.isEmpty);
}
