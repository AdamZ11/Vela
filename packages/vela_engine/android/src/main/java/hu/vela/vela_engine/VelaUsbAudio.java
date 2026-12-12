package hu.vela.vela_engine;

import android.content.Context;
import android.media.AudioAttributes;
import android.media.AudioDeviceInfo;
import android.media.AudioFormat;
import android.media.AudioManager;
import android.media.AudioMixerAttributes;
import android.os.Build;
import android.util.Log;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.TreeSet;

/**
 * Bit-perfect USB-lejátszás Android 14-től (API 34): a rendszer a DAC-ot pontosan a szám
 * formátumára állítja, keverés és átmintavételezés nélkül. A motor (Rust) JNI-n át hívja.
 *
 * <p>A {@code bits} a minták mérete a pufferben (16, 24 vagy 32). A visszatérési érték az
 * USB-eszköz azonosítója ({@link AudioDeviceInfo#getId()}), vagy 0, ha nem megy.
 */
public final class VelaUsbAudio {
    private static final String TAG = "Vela";
    private static AudioManager audio;
    private static AudioDeviceInfo applied;

    private VelaUsbAudio() {}

    static void init(Context context) {
        audio = (AudioManager) context.getSystemService(Context.AUDIO_SERVICE);
    }

    /** Megy-e bit-perfect módon ez a formátum a csatlakoztatott USB DAC-ra. */
    public static synchronized int supports(int rate, int channels, int bits) {
        try {
            AudioDeviceInfo dac = usbOutput();
            if (dac == null || Build.VERSION.SDK_INT < 34) return 0;
            return find(dac, rate, channels, bits) != null ? dac.getId() : 0;
        } catch (Throwable t) {
            Log.w(TAG, "bit-perfect USB: " + t);
            return 0;
        }
    }

    /** A rendszer beállítása erre a formátumra (a többi app hangja addig nem szól). */
    public static synchronized int apply(int rate, int channels, int bits) {
        try {
            AudioDeviceInfo dac = usbOutput();
            if (dac == null || Build.VERSION.SDK_INT < 34) return 0;
            AudioMixerAttributes mixer = find(dac, rate, channels, bits);
            if (mixer == null) return 0;
            if (!audio.setPreferredMixerAttributes(media(), dac, mixer)) return 0;
            applied = dac;
            return dac.getId();
        } catch (Throwable t) {
            Log.w(TAG, "bit-perfect USB: " + t);
            return 0;
        }
    }

    /** A beállítás visszavonása. */
    public static synchronized void release() {
        try {
            if (applied != null && Build.VERSION.SDK_INT >= 34) {
                audio.clearPreferredMixerAttributes(media(), applied);
            }
        } catch (Throwable t) {
            Log.w(TAG, "bit-perfect USB: " + t);
        }
        applied = null;
    }

    /** A DAC neve a felületre. */
    public static synchronized String deviceName() {
        AudioDeviceInfo dac = usbOutput();
        CharSequence name = dac != null ? dac.getProductName() : null;
        return name != null && name.length() > 0 ? name.toString() : "USB DAC";
    }

    private static AudioDeviceInfo usbOutput() {
        return output("usb");
    }

    /**
     * A választható kimenetek, soronként „fajta TAB név TAB megjegyzés”. A fajták: speaker
     * (a telefon hangszórója), wired (vezetékes), usb (USB DAC), bluetooth.
     */
    public static synchronized String outputs() {
        StringBuilder out = new StringBuilder();
        List<String> seen = new ArrayList<>();
        if (audio == null) return "";
        for (AudioDeviceInfo d : audio.getDevices(AudioManager.GET_DEVICES_OUTPUTS)) {
            String kind = kind(d.getType());
            if (kind == null || seen.contains(kind)) continue;
            seen.add(kind);
            out.append(kind).append('\t').append(name(kind, d)).append('\t').append(note(kind, d)).append('\n');
        }
        return out.toString();
    }

    /** Az adott fajtájú csatlakoztatott kimenet azonosítója (0: nincs ilyen). */
    public static synchronized int deviceId(String kind) {
        AudioDeviceInfo d = output(kind);
        return d != null ? d.getId() : 0;
    }

    private static AudioDeviceInfo output(String kind) {
        if (audio == null) return null;
        for (AudioDeviceInfo d : audio.getDevices(AudioManager.GET_DEVICES_OUTPUTS)) {
            if (kind.equals(kind(d.getType()))) return d;
        }
        return null;
    }

    private static String kind(int type) {
        switch (type) {
            case AudioDeviceInfo.TYPE_BUILTIN_SPEAKER:
                return "speaker";
            case AudioDeviceInfo.TYPE_WIRED_HEADSET:
            case AudioDeviceInfo.TYPE_WIRED_HEADPHONES:
            case AudioDeviceInfo.TYPE_LINE_ANALOG:
                return "wired";
            case AudioDeviceInfo.TYPE_USB_DEVICE:
            case AudioDeviceInfo.TYPE_USB_HEADSET:
                return "usb";
            case AudioDeviceInfo.TYPE_BLUETOOTH_A2DP:
            case 26: // TYPE_BLE_HEADSET (API 31)
            case 27: // TYPE_BLE_SPEAKER (API 31)
                return "bluetooth";
            default:
                return null;
        }
    }

    private static String name(String kind, AudioDeviceInfo d) {
        CharSequence product = d.getProductName();
        String p = product != null ? product.toString().trim() : "";
        switch (kind) {
            case "speaker":
                return "A telefon hangszórója";
            case "wired":
                return "Vezetékes fejhallgató";
            case "usb":
                return p.isEmpty() ? "USB DAC" : p;
            default:
                return p.isEmpty() ? "Bluetooth" : p;
        }
    }

    private static String note(String kind, AudioDeviceInfo d) {
        switch (kind) {
            case "usb":
                return usbNote(d);
            case "bluetooth":
                return "A rendszer újrakódolja (pl. LDAC, AAC): bit-perfect nem lehet.";
            default:
                return "A rendszer keverőjén át.";
        }
    }

    /**
     * Az USB DAC bit-perfect állapota a felületre. Ha a telefon nem ad bit-perfect módot, a
     * DAC összes keverő-beállítását naplózza (logcat), hogy kideríthető legyen, miért.
     */
    private static String usbNote(AudioDeviceInfo dac) {
        if (Build.VERSION.SDK_INT < 34) return "Bit-perfect módhoz Android 14 kell; most a keverőn át szól.";
        TreeSet<Integer> rates = new TreeSet<>();
        TreeSet<Integer> bits = new TreeSet<>();
        StringBuilder all = new StringBuilder();
        for (AudioMixerAttributes m : audio.getSupportedMixerAttributes(dac)) {
            AudioFormat f = m.getFormat();
            all.append(String.format(Locale.ROOT, " [%d Hz, kódolás %d, csatornák %d, viselkedés %d]", f.getSampleRate(), f.getEncoding(), f.getChannelMask(), m.getMixerBehavior()));
            if (m.getMixerBehavior() != AudioMixerAttributes.MIXER_BEHAVIOR_BIT_PERFECT) continue;
            rates.add(f.getSampleRate());
            int b = bitsOf(f.getEncoding());
            if (b > 0) bits.add(b);
        }
        if (rates.isEmpty()) {
            Log.i(TAG, "bit-perfect USB: a(z) " + dac.getProductName() + " keverő-beállításai:" + (all.length() > 0 ? all : " nincs"));
            return "Ez a telefon ehhez a DAC-hoz nem ad bit-perfect módot: a rendszer keverője szól.";
        }
        StringBuilder s = new StringBuilder("Bit-perfect: ");
        s.append(khz(rates.first()));
        if (!rates.first().equals(rates.last())) s.append('–').append(khz(rates.last()));
        s.append(" kHz");
        if (!bits.isEmpty()) {
            s.append(", ");
            boolean first = true;
            for (int b : bits) {
                if (!first) s.append('/');
                s.append(b);
                first = false;
            }
            s.append(" bit");
        }
        return s.toString();
    }

    private static String khz(int rate) {
        return rate % 1000 == 0 ? String.valueOf(rate / 1000) : String.format(Locale.ROOT, "%.1f", rate / 1000.0).replace('.', ',');
    }

    private static int bitsOf(int encoding) {
        switch (encoding) {
            case AudioFormat.ENCODING_PCM_16BIT: return 16;
            case AudioFormat.ENCODING_PCM_24BIT_PACKED: return 24;
            case AudioFormat.ENCODING_PCM_32BIT: return 32;
            default: return 0;
        }
    }

    private static AudioMixerAttributes find(AudioDeviceInfo dac, int rate, int channels, int bits) {
        if (Build.VERSION.SDK_INT < 34) return null;
        int encoding = encoding(bits);
        int mask = channels == 1 ? AudioFormat.CHANNEL_OUT_MONO : channels == 2 ? AudioFormat.CHANNEL_OUT_STEREO : 0;
        if (encoding == AudioFormat.ENCODING_INVALID || mask == 0) return null;
        for (AudioMixerAttributes m : audio.getSupportedMixerAttributes(dac)) {
            if (m.getMixerBehavior() != AudioMixerAttributes.MIXER_BEHAVIOR_BIT_PERFECT) continue;
            AudioFormat f = m.getFormat();
            if (f.getSampleRate() == rate && f.getEncoding() == encoding && f.getChannelMask() == mask) return m;
        }
        return null;
    }

    private static int encoding(int bits) {
        switch (bits) {
            case 16: return AudioFormat.ENCODING_PCM_16BIT;
            case 24: return AudioFormat.ENCODING_PCM_24BIT_PACKED;
            case 32: return AudioFormat.ENCODING_PCM_32BIT;
            default: return AudioFormat.ENCODING_INVALID;
        }
    }

    private static AudioAttributes media() {
        return new AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_MEDIA)
                .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                .build();
    }
}
