# Kiadás

A tárolóban három rész ad ki, mindegyik saját címkével: Windows (`windows-vX.Y.Z`, lent),
szerver (`server-vX.Y.Z`) és Android (`android-vX.Y.Z`); ez utóbbi kettő a végén.

# Windows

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

# Szerver

A verzió a gyökér `Cargo.toml` `[workspace.package]` részéből jön.

1. **Docker-kép** (a tároló gyökeréből):

   ```powershell
   docker build -f server/Dockerfile -t ghcr.io/adamz11/vela-server:X.Y.Z -t ghcr.io/adamz11/vela-server:latest `
     --label org.opencontainers.image.source=https://github.com/AdamZ11/Vela .
   docker push ghcr.io/adamz11/vela-server:X.Y.Z
   docker push ghcr.io/adamz11/vela-server:latest
   ```

   A feltöltéshez a `gh` tokennek `write:packages` jog kell (`gh auth refresh -s write:packages`),
   és `gh auth token | docker login ghcr.io -u <felhasználó> --password-stdin`. Az első feltöltés
   után a csomagot a GitHubon nyilvánosra kell állítani (Packages → vela-server → Package
   settings → Change visibility).
2. **Linux-bináris**: a képből (`docker create`, majd `docker cp <id>:/usr/local/bin/vela-server`).
   Debian 13 (trixie) vagy újabb glibc kell hozzá.
3. **Windows-bináris**: `cargo build --release -p vela-server` (SQLX_OFFLINE=true).
4. **Windows-ffmpeg**: `sh tools/ffmpeg/windows-build.sh` (Dockerben, mingw-w64): a kimenet a
   `dist/ffmpeg-windows` mappa (`ffmpeg.exe`, `ffprobe.exe`, `LICENSE-ffmpeg.txt`, `licenszek/`).
   Ellenőrzés: `dist/ffmpeg-windows/ffmpeg.exe -hide_banner -L` LGPL-t írjon. Csak akkor kell
   újraépíteni, ha a `tools/ffmpeg` változott.
5. A bináris mellé a webes admin (`admin-web/dist`, `npm run build`) kerül `web` néven; a szerver
   a `VELA_WEB_DIR`-ből szolgálja ki. A Windows-csomagba a `dist/ffmpeg-windows` teljes tartalma
   `ffmpeg` mappaként kerül (licencekkel együtt – az LGPL miatt kötelező): a szerver magától
   megtalálja (`ffmpeg/ffmpeg.exe`, `ffmpeg/ffprobe.exe` a `vela-server.exe` mellett), nem kell
   `VELA_FFMPEG`. A Linux-csomag nem visz ffmpeget (a disztribúcióét vagy a Docker-képet kell
   használni). Csomagok: `vela-server-X.Y.Z-windows-x64.zip`,
   `vela-server-X.Y.Z-linux-x64.tar.gz`, mellé `.sha256`.
6. `gh release create server-vX.Y.Z <csomagok> --title "Vela szerver X.Y.Z" --notes-file jegyzet.md --latest=false`

A szerver frissítője (a webes admin Frissítés oldala, `server/src/update.rs`) erre épít, ezért
ezek ne változzanak:

- a címke `server-vX.Y.Z` (az előzetes és a piszkozat kiadást kihagyja);
- a csomagnevek `vela-server-X.Y.Z-windows-x64.zip` és `vela-server-X.Y.Z-linux-x64.tar.gz`, mellettük
  `<név>.sha256` egy sorral: `<sha256> *<név>`;
- a csomagban a `vela-server-X.Y.Z/` mappa, benne a `vela-server(.exe)` és a `web/` mappa;
- a Docker-kép `ghcr.io/adamz11/vela-server:X.Y.Z` (a frissítő segédtároló ezt tölti le), és a
  `:latest` is legyen feltöltve;
- a jegyzet (Markdown) az admin Frissítés oldalán jelenik meg.

Az elemző (`analyzer`) képét nem töltjük fel: az Essentia AGPL-licences, ezért a compose helyben
építi.

# Android

A verzió az `app-android/pubspec.yaml`-ból jön.

1. **Aláírás**: a kiadási kulcs a tárolón kívül van (`D:/Dev/vela-kulcsok`: `vela-release.jks`
   és `key.properties`). A build akkor ír alá vele, ha a `VELA_ANDROID_SIGNING` erre a
   `key.properties`-re mutat; különben a debug kulccsal (fejlesztéshez). **A kulcsról legyen
   biztonsági másolat**: ha elvész, a telepített appok nem frissíthetők, csak eltávolítás után.
2. Build: `flutter build apk --release` (az `app-android` mappában), utána `./gradlew --stop`.
3. A kimenet `Vela-X.Y.Z.apk` néven, mellé `.sha256`.
4. `gh release create android-vX.Y.Z Vela-X.Y.Z.apk Vela-X.Y.Z.apk.sha256 --title "Vela Android X.Y.Z" --notes-file jegyzet.md --latest=false`

Ha a telefonon a debug kulccsal aláírt Vela van, az első kiadási APK csak annak eltávolítása után
települ (az eltérő aláírás miatt).
