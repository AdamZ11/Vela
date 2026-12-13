# Kiadás (Windows)

A Windows app a GitHub-kiadásokból frissül: a telepített Vela indításkor (legfeljebb 12
óránként) megnézi a legújabb kiadást, és ha az újabb, a felső sávban jelez. Ehhez a kiadásnak
pontosan így kell kinéznie.

## 1. Verzió

- `app-windows/pubspec.yaml`: `version: X.Y.Z+N`
- `app-windows/lib/src/version.dart`: `velaVersion = 'X.Y.Z'`

A kettőnek egyeznie kell (a `setup_test.dart` ellenőrzi).

## 2. Tesztek

```powershell
cd app-windows; flutter analyze; flutter test
cargo test -p vela-setup -p vela_engine_bridge
```

## 3. A telepítő

```powershell
Remove-Item Env:VELA_ASIO_SDK -ErrorAction SilentlyContinue   # a nyilvános kiadás ASIO nélkül
.\scripts\windows-telepito.ps1
```

A nyilvános kiadásba nem kerül ASIO: az ASIO SDK-t a Steinberg-licenc alapján csak saját
használatra fordítjuk be (lásd a döntési naplót). ASIO nélkül a WASAPI kizárólagos mód és a DSD
(DoP-pal) ugyanúgy működik.

Eredmény: `dist\Vela-Setup-X.Y.Z.exe` és `dist\Vela-Setup-X.Y.Z.exe.sha256`
(`<sha256> *Vela-Setup-X.Y.Z.exe`). A `dist/` nem kerül a repóba.

## 4. Próba

- Parancsikon és bejegyzés nélkül, egy próbamappába:
  `dist\Vela-Setup-X.Y.Z.exe --rendszer-nelkul --hely D:\Teszt\Vela`
- Valódi telepítés: dupla kattintás a telepítőre. Eltávolítás: Gépház → Alkalmazások →
  Telepített alkalmazások → Vela → Eltávolítás.

## 5. GitHub-kiadás

```powershell
gh release create windows-vX.Y.Z dist\Vela-Setup-X.Y.Z.exe dist\Vela-Setup-X.Y.Z.exe.sha256 `
  --title "Vela Windows X.Y.Z" --notes-file jegyzet.md --latest
```

- A címke `windows-vX.Y.Z` legyen; a frissítő ebből olvassa a verziót. A tárolóban a szerver
  (`server-v…`) és az Android-app (`android-v…`) is ad ki: a frissítő ezeket kihagyja.
- A Windows-kiadás legyen a „Latest” (`--latest`), a többi `--latest=false`: a 0.1.2-es és
  régebbi appok még a „Latest” kiadást nézik.
- A jegyzet pontokba szedett része (`- …` sorok) jelenik meg az app „Mi újság?” ablakában.
- Előzetes kiadás (`--prerelease`): a frissítő nem ajánlja fel, így próbára jó.
- A telepítő nincs aláírva: a jegyzetben szerepeljen, hogy a SmartScreen első futtatáskor
  figyelmeztet („További információ” → „Futtatás mindenképp”).

## Hogyan frissül a telepített Vela

1. Letölti a telepítőt és a `.sha256`-ot (csak a `github.com/AdamZ11/Vela/releases/download/`
   alól), és ellenőrzi az ellenőrzőösszeget.
2. Ha szól valami, a szám végéig vár (vagy „Most”).
3. Elindítja a telepítőt `--frissites --var <pid> --hely <mappa>` kapcsolókkal, és kilép.
4. A telepítő megvárja a kilépést, a `Vela.uj` mappába másol, cserél, és elindítja az új Velát.
