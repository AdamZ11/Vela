# Design

| Mappa | Tartalom |
|---|---|
| [`arculat/`](arculat/) | Az átvett, teljes arculati csomag (logók, ikonok, splash, funkciójelek, mixborítók, képernyőtervek, leírások). **Nem szerkesztjük**: ha új verzió jön, egészben cseréljük. Kezdd a [`00-OLVASS-EL`](arculat/00-OLVASS-EL-Vela-arculati-kezikonyv.txt) fájllal. |
| [`tokens/vela.tokens.json`](tokens/vela.tokens.json) | A design tokenek **egyetlen forrása** (színek, betűk, térközök, mozgás). |
| [`tokens/build/`](tokens/build/) | Generált fájlok: `vela-tokens.css` (admin), `vela_tokens.g.dart` (appok). Kézzel nem szerkesztjük. |

Az `arculat/07-design-tokenek/` mappa az eredeti, átvett tokenfájlokat tartalmazza csak
referenciaként; azok helyett a `tokens/vela.tokens.json` érvényes. Az eltérések okai:
[`docs/dontesek.md`](../docs/dontesek.md#az-arculati-csomag-ellentmondásai--feloldás).

Generálás és ellenőrzés:

```sh
python tools/tokens/generate.py
python tools/tokens/generate.py --check
```
