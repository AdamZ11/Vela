# Az appok kinézete – a választás

A Windows és az Android app kinézete, ahogy a [kinézet-ötletek](kinezet-otletek.html) oldal alapján
kiválasztottuk (2026-12-11). A kódok az ötletoldal jelöléseit követik.

## Irány

**B – Borítófény.** A csomag elrendezése marad, de az éppen látható borító színei fényként átjárják az
ablakot (elmosott fényfoltok, albumváltáskor lassan átszíneződnek), a sávok és panelek áttetsző üvegek, a
borítók alatt saját színű, puha fény van.

## Részek

| Rész | Windows | Android |
| --- | --- | --- |
| Navigáció | N1 – teljes oldalsáv (üvegként) | M1 – alsó sáv (áttetsző) |
| Lejátszó | P2 – üvegsáv | m1 – kártya (üvegként) |
| Most szól | W5 – bakelit | S2 – borítófény |
| Albumrács | G4 – fénylő borítók + G5 lista nézet váltógombbal (az app megjegyzi) | G4 |
| Album fejléce | H5 – borítófény | H5 |
| Számlista sorai | R4 – borítóval | R4 |
| Minőségjelvény | Q1 – keretes, mono | Q1 |
| Bit-perfect, jelút | J1 – pont és szöveg a lejátszósávban, kattintásra a részletek | ugyanígy a mini lejátszón és a Most szólon |
| Lejátszási sor | U2 – lebegő üvegpanel | U4 – felhúzható alsó lap |
| Keresés | K2 – lenyíló találatok a felső mezőből; Enterre a teljes találati oldal | K4 – saját Keresés fül |
| Belépés | L1 – kétoldalas | L4 – jelszóval, alatta „Belépés QR-kóddal” |
| Üres zenetár, nincs találat | Ü2 – a jel szaggatott rajza, rövid szöveg, ha van teendő, egy gomb | Ü2 |
| Nincs kapcsolat | Ü4 azonnal (az oldalsáv állapotkártyája piros), 10 mp után Ü3 is (sáv a tartalom fölött, „Most” újrapróbálással) | ugyanígy, a sáv a tartalom tetején |

## Közös

- **Splash:** X3 – borítómozaik: a gyorsítótárban lévő borítók egymás után felvillannak a jel mögött,
  alatta „Zenetár betöltése”. Első indításkor (még nincs borító) a csomag X1-es animációja
  (`design/arculat/03-splash`). Előtte a rendszer saját indítóképernyője; 250 ms áttűnés az appba;
  csökkentett mozgásnál álló kép.
- **Üzenetek:** pontosan, mint a webes adminban – sziget felül középen (egyszerre egy, körben az időzítő,
  rámutatva megáll, hibánál bezárásig marad) és elnémuló hullám a mezőhibáknál.
- **Animációk:** mind a 24 minta (1–24), **Visszafogott** tempóval (×0,65, rugó nélkül, mint az adminban).
  A bakelit forgása a W5 Most szólhoz tartozik; szünetnél megáll. Csökkentett mozgásnál minden azonnali.
- Az első változatban csak az látszik, ami működik: Videók, Felfedezés, Automix, dalszöveg később jön.
