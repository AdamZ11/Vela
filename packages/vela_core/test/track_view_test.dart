import 'package:flutter_test/flutter_test.dart';
import 'package:vela_api/vela_api.dart' as api;
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

void main() {
  test('MQA leírása a Fájl fülön', () {
    expect(mqaDescription(192000), 'eredetileg 192 kHz · a DAC bontja ki, ha bit-perfect kapja');
    expect(mqaDescription(352800), 'eredetileg 352,8 kHz · a DAC bontja ki, ha bit-perfect kapja');
    expect(mqaDescription(null), 'a DAC bontja ki, ha bit-perfect kapja');
  });

  test('az MQA-szűrő színe', () {
    expect(toneOfServer(api.Quality.mqa), TagTone.mqa);
  });
}
