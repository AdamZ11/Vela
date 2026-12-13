import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_ui/vela_ui.dart';

Widget _app(Widget child) => MaterialApp(theme: VelaTheme.dark(), home: Scaffold(body: Center(child: SizedBox(width: 600, child: child))));

void main() {
  testWidgets('jelút panel: lépések és állapot', (tester) async {
    await tester.pumpWidget(_app(const SignalPathPanel(
      bitPerfect: true,
      statusText: 'Bit-perfect',
      steps: [
        SignalStep('Forrás', 'DSF · DSD128 · 5,6448 MHz · 1 bit'),
        SignalStep('Átvitel', 'DoP · 24 bit / 352,8 kHz konténer'),
        SignalStep('Kimenet', 'FiiO BTR17 · kizárólagos mód · hangerő a DAC-on'),
      ],
    )));
    expect(find.text('Jelút'), findsOneWidget);
    expect(find.text('Bit-perfect'), findsOneWidget);
    expect(find.text('DoP · 24 bit / 352,8 kHz konténer'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('folyamatjelző: kattintásra a hely szerinti pozícióra teker', (tester) async {
    Duration? sought;
    await tester.pumpWidget(_app(VelaSeekBar(
      position: const Duration(seconds: 30),
      duration: const Duration(seconds: 200),
      onSeek: (d) => sought = d,
    )));
    expect(find.text('0:30'), findsOneWidget);
    expect(find.text('3:20'), findsOneWidget);
    final bar = tester.getRect(find.byType(CustomPaint).last);
    await tester.tapAt(Offset(bar.left + bar.width * 0.75, bar.center.dy));
    await tester.pump();
    expect(sought, const Duration(seconds: 150));
  });

  testWidgets('címkék és gombok', (tester) async {
    var taps = 0;
    await tester.pumpWidget(_app(Row(children: [
      const FormatTag('DSD128', tone: TagTone.dsd),
      const FormatTag('2.0'),
      VelaPlayButton(playing: true, onPressed: () => taps++),
      VelaIconButton(icon: VelaIcons.next, label: 'Következő', onPressed: () => taps++),
    ])));
    await tester.tap(find.byType(VelaPlayButton));
    await tester.tap(find.byType(VelaIconButton));
    expect(taps, 2);
    expect(find.byTooltip('Szünet'), findsOneWidget);
  });

  testWidgets('MQA-jelvény és EXPLICIT-jel', (tester) async {
    await tester.pumpWidget(_app(const Row(children: [MqaTag(), ExplicitMark()])));
    expect(find.text('MQA'), findsOneWidget);
    expect(find.text('E'), findsOneWidget);
    expect(find.bySemanticsLabel('Szókimondó'), findsOneWidget);
  });

  test('Connect-ikon pulzálás: mindig pontosan egy ív világít', () {
    final steps = [for (var i = 0; i < 100; i++) connectPulseArc(i / 100)];
    expect(steps.toSet(), {0, 1, 2});
    expect(connectPulseArc(0.999), 2);
    expect(connectPulseArc(1), 2);
  });
}
