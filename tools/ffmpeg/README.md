# Saját ffmpeg (csak LGPL)

A Vela szerver az ffmpeget és az ffprobe-ot külön folyamatként indítja. A Docker-kép és a
Windows-szervercsomag nem a disztribúciók teljes ffmpeg-jét viszi, hanem egy szűkített,
**csak LGPL-es** buildet: csak az van benne, ami a Velának kell. Nincs `--enable-gpl`, nincs
`--enable-nonfree`, nincs x264/x265; a `build-ffmpeg.sh` ezt ellenőrzi is (a kapcsolólistán és a
lefordított `config.h`-ban).

| Fájl | Mire való |
| --- | --- |
| `configure-flags.txt` | a configure-kapcsolók – **az egyetlen hely**, ahol a build tartalma fel van sorolva |
| `configure-flags-teszt.txt` | csak a teszt-buildhez: lavfi, `sine`, `testsrc2`, `anullsrc`, `mpeg4` kódoló |
| `forrasok.env` | rögzített verziók, hivatalos upstream URL-ek, SHA-256 |
| `letolt.sh` | letöltés és SHA-256-ellenőrzés (csak Docker-buildben fut) |
| `build-ffmpeg.sh` | configure + make a fenti kapcsolókkal (Linuxon és Windowsra is) |
| `Dockerfile.windows`, `windows-build.sh` | statikus `ffmpeg.exe`/`ffprobe.exe` mingw-w64-gyel |
| `LICENSE-ffmpeg.txt` | a binárisok mellé kerülő licenc- és forrásmegjegyzés |

## Verziók

| Összetevő | Verzió | Licenc | Linuxon | Windowson |
| --- | --- | --- | --- | --- |
| FFmpeg | 8.1.4 | LGPL 2.1+ | forrásból | forrásból |
| libsoxr | 0.1.3 | LGPL 2.1+ | Debian `libsoxr-dev` | forrásból, OpenMP nélkül |
| libopus | 1.5.2 | BSD | Debian `libopus-dev` | forrásból |
| libdav1d | 1.5.5 (Debian: 1.5.1) | BSD | Debian `libdav1d-dev` | forrásból |
| zimg | 3.0.6 (Debian: 3.0.5) | WTFPL | Debian `libzimg-dev` | forrásból |
| zlib | – | zlib | Debian `zlib1g-dev` | Debian `libz-mingw-w64-dev` |

A pontos URL-ek és hash-ek a `forrasok.env`-ben vannak. Linuxon az ffmpeg statikusan tartalmazza
a saját könyvtárait (libavcodec stb.), a külső könyvtárakat megosztottként (`.so`) használja; a
futtatókép ezért a `libsoxr0 libopus0 libdav1d7 libzimg2` csomagokat telepíti. Windowson
minden az exe-kbe van fordítva, csak a Windows rendszer-DLL-jei kellenek.

## Mi van benne és miért

**Átkódolás** (`server/src/transcode.rs`, mobilnet): FLAC 16 bit soxr-es átmintavételezéssel és
ditherrel, Opus Oggban; a DSD (dsf, dff) PCM-re alakul.

**Zenei videók, koncertfilmek**: `ffprobe -of json` (sávok, kodekek, színtér/HDR-címkék,
fejezetek, címkék); borítókép egy képkockából (JPEG), HDR (PQ/HLG) esetén zscale + tonemap
SDR-re; hangkivonat FLAC-ba (24 vagy 16 bit, igény szerint sztereó lekeveréssel); hangszint-elemzés
a dalhatárokhoz (mono, alacsony mintavétel, nyers PCM csőbe; silencedetect, ebur128, astats,
volumedetect).

| Rész | Bekapcsolva |
| --- | --- |
| Protokoll | `file`, `pipe` (nincs hálózat) |
| Demuxer | flac, wav, w64, aiff, caf, mov (mp4/m4a/mov), matroska (mkv/mka/webm), ogg, mp3, aac, ac3, eac3, dts, dtshd, truehd, mlp, dsf, iff (dff), mpegts (ts/m2ts), mpegps (mpg/vob), wv, image2, mjpeg |
| Hangdekóder | flac, alac, wavpack, aac, aac_latm, ac3, eac3, dca (DTS, DTS-HD MA), truehd, mlp, opus, vorbis, mp1/mp2/mp3 (+float), dsd_* (4 féle), pcm_* (s8/u8/s16/s24/s32 le/be, planar, f32/f64, bluray, dvd) |
| Videódekóder | h264, hevc, vp8, vp9, libdav1d (AV1), mpeg1video, mpeg2video, mpeg4 (+h263), vc1, wmv3; képek: mjpeg, png |
| Kódoló | flac, libopus, mjpeg, pcm_s16le, pcm_s24le, pcm_s32le, pcm_f32le, wrapped_avframe (`-f null`) |
| Muxer | flac, ogg, opus, matroska, wav, f32le, s16le, s32le, image2, image2pipe, mjpeg, null |
| Parser | flac, aac, aac_latm, ac3, dca, mlp, opus, vorbis, mpegaudio, h264, hevc, vp8, vp9, av1, mpegvideo, mpeg4video, vc1, mjpeg, png |
| Hangszűrő | aresample (soxr), aformat, anull, atrim, asetpts, pan, astats, ebur128, silencedetect, volumedetect |
| Képszűrő | scale, zscale, tonemap, format, null, trim, setpts, setparams, setsar, select, thumbnail, fps, bwdif, yadif, transpose, hflip, vflip (+rotate), crop, pad |
| Bitstream-szűrő | csak amit a fentiek maguk húznak be (vp9_superframe(_split), aac_adtstoasc, pgs_frame_merge) |

Kimarad minden más: hálózat, eszközök (avdevice), ffplay, hardveres gyorsítás, minden más
kodek, formátum és szűrő. Ha új funkció kell, a `configure-flags.txt`-be kell felvenni (és ide).

## Fordítás

Linux (a szerver képének része, a tároló gyökeréből):

```sh
docker build -f server/Dockerfile -t vela-server .
# csak az ffmpeg, tesztforrásokkal (sine, testsrc2, mpeg4 kódoló):
docker build -f server/Dockerfile --target ffmpeg --build-arg FFMPEG_TESZT=1 -t vela-ffmpeg:teszt .
```

Windows (a kimenet a `dist/ffmpeg-windows` mappa: `ffmpeg.exe`, `ffprobe.exe`,
`LICENSE-ffmpeg.txt`, `licenszek/`):

```sh
sh tools/ffmpeg/windows-build.sh
```

Verziófrissítés: a `forrasok.env`-ben az URL és a SHA-256 cseréje (a hash-t az upstream
`.sha256`/aláírás alapján ellenőrizve), utána mindkét build és a tesztek újra.

## Licenc (LGPL) a terjesztéshez

- A binárisok mellé mindig kerül: `LICENSE-ffmpeg.txt`, az FFmpeg `COPYING.LGPLv2.1`, a
  `configure-flags.txt` és a `forrasok.env` (a pontos forrás). A Docker-képben:
  `/usr/local/share/doc/vela-ffmpeg/` (plusz `buildconf.txt`); a Windows-csomagban az `ffmpeg`
  mappában, a külső könyvtárak licenceivel (`licenszek/`).
- A forrás a változatlan upstream tarball (`forrasok.env`), a build ebből a mappából
  reprodukálható.
- A szerver nem linkeli az FFmpeget, csak futtatja; a Vela saját kódjának licence ettől független.
