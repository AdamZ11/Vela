import 'package:flutter_test/flutter_test.dart';
import 'package:vela/src/now_playing/top_bar.dart';

void main() {
  test('a kimenet rövid neve', () {
    expect(shortDeviceName('Hangszórók (FiiO BTR17)'), 'FiiO BTR17');
    expect(shortDeviceName('Speakers (Topping D90SE)'), 'Topping D90SE');
    expect(shortDeviceName('Hangszórók (Realtek(R) Audio)'), 'Realtek(R) Audio');
    expect(shortDeviceName('Digital Audio (S/PDIF) (High Definition Audio Device)'), 'Digital Audio (S/PDIF)');
    expect(shortDeviceName('ASUS VG27A (NVIDIA High Definition Audio)'), 'ASUS VG27A');
    expect(shortDeviceName('RME ADI-2 DAC'), 'RME ADI-2 DAC');
  });
}
