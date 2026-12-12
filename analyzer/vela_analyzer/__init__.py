"""Vela zeneelemző: munkát kér a Vela-szervertől, elemzi a számokat (Essentia), és visszaküldi
az eredményt.

Két szakasz van, külön verzióval: a gyors jelfeldolgozás (tempó, ütemek, hangnem, hangosság,
intro és outro) és a lassabb gépi tanulás (energia, hangulat, műfaj, hasonlósági ujjlenyomat).
Ha egy szakasz verziója nő, a szerver minden számot újra kioszt abból a szakaszból.
"""

SIGNAL_VERSION = 1
MODEL_VERSION = 1
VERSION = "1.0"
USER_AGENT = "Vela-Analyzer/1.0 ( https://github.com/AdamZ11/Vela )"
