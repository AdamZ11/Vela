# vela_core

A Windows és az Android app közös, felület nélküli része (Riverpod):

- **munkamenet** (`sessionProvider`): bejelentkezés, párosítás, kijelentkezés, a token tárolása
  egy platformonként megadott `TokenStore`-ban (Windowson DPAPI, Androidon a rendszer kulcstárolója);
- **kapcsolat** (`connectionProvider`): a szerver elérhetősége, újrapróbálás;
- **borítók**: lemezes gyorsítótár, a borító színe;
- **a zenetár adatai**: kezdőlap, albumok, előadók, mappák, listák, kedvencek, és a listák műveletei;
- **lejátszásvezérlő** (`playerProvider`): sor, keverés, „következőként”, eltávolítás, rendezés,
  meghallgatás jelentése; a motort a `vela_engine` adja;
- **beállítások**: kimenet, minőség, nézetek.

Teszthez: `package:vela_core/testing.dart` (hamis motor, szerver, munkamenet).

```powershell
flutter test
```
