/// A bejelentkezés tokenjének tárolója (platformonként más; teszthez helyettesíthető).
abstract interface class TokenStore {
  Future<String?> read();
  Future<void> write(String token);
  Future<void> clear();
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
