package hu.vela.vela_engine;

import android.content.Context;
import android.media.AudioAttributes;
import android.media.AudioDeviceInfo;
import android.media.AudioFormat;
import android.media.AudioManager;
import android.media.AudioMixerAttributes;
import android.os.Build;
import android.util.Log;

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
        if (audio == null) return null;
        for (AudioDeviceInfo d : audio.getDevices(AudioManager.GET_DEVICES_OUTPUTS)) {
            int type = d.getType();
            if (type == AudioDeviceInfo.TYPE_USB_DEVICE || type == AudioDeviceInfo.TYPE_USB_HEADSET) return d;
        }
        return null;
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
