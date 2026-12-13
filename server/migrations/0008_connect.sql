-- Vela Connect: az app munkamenetei egyben a lejátszó eszközök. Az app a kapcsolódáskor
-- megmondja, milyen eszköz (windows / android) és milyen kimenetre szól, hogy a lista
-- akkor is meg tudja mutatni, amikor épp nincs csatlakozva.
ALTER TABLE sessions
    ADD COLUMN platform text CHECK (platform IN ('windows', 'android')),
    ADD COLUMN output   text;
