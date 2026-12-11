import 'dart:convert';
import 'dart:ffi';
import 'dart:io';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';
import 'package:shared_preferences/shared_preferences.dart';

/// A bejelentkezés tokenjének tárolója (teszthez helyettesíthető).
abstract interface class TokenStore {
  Future<String?> read();
  Future<void> write(String token);
  Future<void> clear();
}

/// Windowson a felhasználó fiókjához kötött DPAPI-titkosítással a beállítások között: más
/// felhasználó vagy másik gép nem tudja visszafejteni.
final class DpapiTokenStore implements TokenStore {
  DpapiTokenStore(this._prefs);
  final SharedPreferencesWithCache _prefs;
  static const _key = 'server.token';

  @override
  Future<String?> read() async {
    final stored = _prefs.getString(_key);
    if (stored == null) return null;
    try {
      return utf8.decode(_Dpapi.unprotect(base64.decode(stored)));
    } catch (_) {
      await clear();
      return null;
    }
  }

  @override
  Future<void> write(String token) => _prefs.setString(_key, base64.encode(_Dpapi.protect(utf8.encode(token))));

  @override
  Future<void> clear() => _prefs.remove(_key);
}

/// Csak memóriában (más platformokon, és ha a felhasználó nem kéri a megjegyzést).
final class MemoryTokenStore implements TokenStore {
  String? _token;
  @override
  Future<String?> read() async => _token;
  @override
  Future<void> write(String token) async => _token = token;
  @override
  Future<void> clear() async => _token = null;
}

TokenStore platformTokenStore(SharedPreferencesWithCache prefs) => Platform.isWindows ? DpapiTokenStore(prefs) : MemoryTokenStore();

final class _Blob extends Struct {
  @Uint32()
  external int cbData;
  external Pointer<Uint8> pbData;
}

typedef _CryptNative = Int32 Function(Pointer<_Blob>, Pointer<Utf16>, Pointer<_Blob>, Pointer<Void>, Pointer<Void>, Uint32, Pointer<_Blob>);
typedef _CryptDart = int Function(Pointer<_Blob>, Pointer<Utf16>, Pointer<_Blob>, Pointer<Void>, Pointer<Void>, int, Pointer<_Blob>);
typedef _UnprotectNative = Int32 Function(
    Pointer<_Blob>, Pointer<Pointer<Utf16>>, Pointer<_Blob>, Pointer<Void>, Pointer<Void>, Uint32, Pointer<_Blob>);
typedef _UnprotectDart = int Function(Pointer<_Blob>, Pointer<Pointer<Utf16>>, Pointer<_Blob>, Pointer<Void>, Pointer<Void>, int, Pointer<_Blob>);

abstract final class _Dpapi {
  static final _crypt32 = DynamicLibrary.open('crypt32.dll');
  static final _kernel32 = DynamicLibrary.open('kernel32.dll');
  static final _protect = _crypt32.lookupFunction<_CryptNative, _CryptDart>('CryptProtectData');
  static final _unprotect = _crypt32.lookupFunction<_UnprotectNative, _UnprotectDart>('CryptUnprotectData');
  static final _localFree = _kernel32.lookupFunction<Pointer<Void> Function(Pointer<Void>), Pointer<Void> Function(Pointer<Void>)>('LocalFree');

  /// CRYPTPROTECT_UI_FORBIDDEN: soha ne kérdezzen semmit.
  static const _uiForbidden = 0x1;

  static Uint8List protect(List<int> data) => _run(data, (input, output) => _protect(input, nullptr, nullptr, nullptr, nullptr, _uiForbidden, output));

  static Uint8List unprotect(List<int> data) =>
      _run(data, (input, output) => _unprotect(input, nullptr, nullptr, nullptr, nullptr, _uiForbidden, output));

  static Uint8List _run(List<int> data, int Function(Pointer<_Blob>, Pointer<_Blob>) call) {
    return using((arena) {
      final input = arena<_Blob>();
      final output = arena<_Blob>();
      final bytes = arena<Uint8>(data.isEmpty ? 1 : data.length);
      bytes.asTypedList(data.length).setAll(0, data);
      input.ref
        ..cbData = data.length
        ..pbData = bytes;
      if (call(input, output) == 0) throw const FileSystemException('A Windows nem tudta titkosítani vagy visszafejteni a tokent.');
      try {
        return Uint8List.fromList(output.ref.pbData.asTypedList(output.ref.cbData));
      } finally {
        _localFree(output.ref.pbData.cast());
      }
    });
  }
}
