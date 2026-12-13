# Vela zeneelemző

Külön konténer, amely a Vela-szerver API-ján kér munkát, elemzi a számokat
([Essentia](https://essentia.upf.edu/)), és visszaküldi az eredményt. A zenei mappát nem látja: a
fájlokat a szervertől tölti le, a saját tokenjével.

| Szakasz | Mit ad | Idő / szám (1 mag) |
|---|---|---|
| `signal` (jelfeldolgozás) | tempó és ütemek, hangnem (Camelot), hangosság (EBU R128, valódi csúcs), intro vége, outro kezdete | ~1–4 mp |
| `model` (gépi tanulás) | energia és hangulat (valencia–arousal), hangulatcímkék, táncolhatóság, műfaj és stílus (Discogs 400), 512 elemű hasonlósági ujjlenyomat | ~3–8 mp |

Előbb a gyors jelfeldolgozás fut végig a zenetáron, utána a gépi tanulás. Ha egy szakasz
verziója (`vela_analyzer/__init__.py`) nő, a szerver minden számot újra kioszt abból a szakaszból.

## Futtatás

A [`deploy/compose.yaml`](../deploy/compose.yaml) `analyzer` szolgáltatása; a beállításait a
[`worker.py`](vela_analyzer/worker.py) eleje sorolja fel (`VELA_URL`, `VELA_ANALYZER_TOKEN`,
`VELA_ANALYZER_THREADS`, …).

## Tesztek

```sh
python -m unittest discover -s tests -v          # csak numpy kell hozzá
docker build -t vela-analyzer:local .
docker run --rm --entrypoint python vela-analyzer:local -m unittest discover -s tests
```

## Licencek

- Az Essentia az AGPL-3.0 licenc alatt áll (Music Technology Group, Universitat Pompeu Fabra).
  A képbe a PyPI-ról kerül, a forrása: https://github.com/MTG/essentia
- A modellek (Discogs-EffNet, MusiCNN, a hangulat-, táncolhatóság-, műfaj- és DEAM-fejek) a
  CC BY-NC-SA 4.0 alatt: csak nem kereskedelmi célra. Nincsenek a képben; az elemző első
  induláskor tölti le őket az essentia.upf.edu-ról, és ellenőrzi az SHA-256 összegüket
  ([`models.py`](vela_analyzer/models.py)).
