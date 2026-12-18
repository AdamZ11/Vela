/// Az app verziója (a `pubspec.yaml`-lal egyezik; egy teszt ellenőrzi). A telepítő és a
/// frissítő ezt hasonlítja a GitHub-kiadások címkéjéhez (`v0.1.0`).
const velaVersion = '0.1.10';

/// A GitHub-tároló, ahonnan a frissítések jönnek.
const velaRepository = 'AdamZ11/Vela';

/// A kérések azonosítója (a szerver felé is ezt küldjük).
const velaUserAgent = 'Vela/$velaVersion ( https://github.com/$velaRepository )';
