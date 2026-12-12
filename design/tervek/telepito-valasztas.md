# A Windows-telepítő kinézete – a választás

A [telepítő-ötletek](telepito-otletek.html) oldal alapján kiválasztva (2026-12-12). A kódok az ötletoldal
jelöléseit követik.

## Irány

**A – Hi-fi doboz (a minta).** Képi bal panel (300 px) a nagy vitorla-vízjellel, a logóval, a szlogennel és
a minőségcímkékkel; jobbra tárgyszerű tartalom pontos adatokkal (monospace értékek). A bal panel színe a
hangulatot követi: meleg (üdvözlés, beállítások, telepítés, frissítés), hideg (kész), halvány (hiba,
eltávolítás); a váltás 600 ms.

## Részek

| Rész | Választás |
| --- | --- |
| Haladásjelző | P1 – hullámforma (64 sáv, a kész rész spektrumszínű) |
| Telepítés közben | F1 – funkció-bemutató a bal panelen (Automix → Dalszöveg → Connect → Bit-perfect, 5 mp-enként) |
| Kész képernyő | K1 – szerver- és DAC-kártya; több szervernél lista, találat nélkül magyarázó szöveg |
| Nyitás | N1 – beúszás (0,98 → 1, 200 ms), a vízjel 1200 ms alatt a helyére úszik |
| Képernyőváltás | V1 – áttűnés és 12 px csúszás |
| A „kész” pillanat | E1 – a pipa kirajzolódik, a kártyák lépcsőzve beúsznak |
| Hiba | H1 – az ikon egyszer „bólint” |
| Indító splash (az appban) | S1 – marad az X3 borítómozaik |

Tempó: mint az appban (visszafogott, rugó nélkül); csökkentett mozgásnál minden azonnali.

## Ami a mintától eltér (az ötletoldal 7. pontja szerint)

- Felhasználói telepítés rendszergazda nélkül: `%LOCALAPPDATA%\Programs\Vela`, nincs UAC. A Connect az app
  tálcás része (a Windowszal indul, ha kéred), nem szolgáltatás; az ASIO és a WASAPI a hangmotorban van, így
  nincs „Összetevők” lista.
- Nincs licenc-jelölő; a nyílt forrású részek licencei egy „Licencek” linken.
- Kódaláíró tanúsítvány nincs (SmartScreen az első futtatáskor figyelmeztet); a frissítéseket saját kulccsal
  írjuk alá, az app csak ellenőrzött csomagot telepít a saját szerverről.
- A Kész képernyő szervere (mDNS) és DAC-ja (a hangmotor eszközlistája) valódi.
- Csendes telepítés: `Vela-Setup.exe /quiet`; nyelv a Windows szerint (magyar/angol).
- Ikonok: a minta `vela-setup.ico` és `vela-uninstall.ico` fájljai.

A telepítő a kiadási lépésben készül (saját Rust program, böngészőmotor nélkül).
