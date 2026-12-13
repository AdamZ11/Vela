import 'package:connectivity_plus/connectivity_plus.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vela_mobile/src/platform.dart';
import 'package:vela_mobile/src/start/qr_page.dart';

void main() {
  test('a Windows app és az admin QR-kódja', () {
    final login = VelaQr.parse('vela://login?code=482913&server=http%3A%2F%2Fvela.local%3A8080');
    expect(login?.kind, 'login');
    expect(login?.code, '482913');
    expect(login?.server, Uri.parse('http://vela.local:8080'));

    final pair = VelaQr.parse('vela://pair?code=482%20913&server=http%3A%2F%2F192.168.1.20%3A8080');
    expect(pair?.kind, 'pair');
    expect(pair?.code, '482913');
    expect(pair?.server?.host, '192.168.1.20');
  });

  test('idegen vagy hibás kód', () {
    expect(VelaQr.parse('https://example.com/?code=123456'), isNull);
    expect(VelaQr.parse('vela://login?code=12345'), isNull);
    expect(VelaQr.parse('vela://other?code=123456'), isNull);
    expect(VelaQr.parse(null), isNull);
  });

  test('azonos szerver más írásmóddal', () {
    expect(sameServer(Uri.parse('http://Vela.local:8080/'), Uri.parse('http://vela.local:8080')), isTrue);
    expect(sameServer(Uri.parse('http://vela.local:8080'), Uri.parse('http://vela.local:9090')), isFalse);
  });

  test('Wi-Fi vagy mobilnet', () {
    expect(networkKindOf([ConnectivityResult.wifi]), NetworkKind.wifi);
    expect(networkKindOf([ConnectivityResult.ethernet]), NetworkKind.wifi);
    expect(networkKindOf([ConnectivityResult.mobile, ConnectivityResult.vpn]), NetworkKind.mobile);
    expect(networkKindOf([ConnectivityResult.none]), NetworkKind.mobile);
  });
}
