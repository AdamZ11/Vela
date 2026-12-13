package hu.vela.vela_engine;

import android.util.Log;

import io.flutter.embedding.engine.plugins.FlutterPlugin;

/**
 * A hangmotor Android-oldali indítása: a Dart oldal FFI-n át használja a motort, de a
 * bit-perfect USB-lejátszáshoz a motornak a rendszer Java API-ja kell ({@link VelaUsbAudio}).
 * Itt töltjük be a könyvtárat a JVM-be is, és átadjuk neki a JavaVM-et.
 */
public class VelaEnginePlugin implements FlutterPlugin {
    private static boolean loaded;

    @Override
    public void onAttachedToEngine(FlutterPluginBinding binding) {
        VelaUsbAudio.init(binding.getApplicationContext());
        VelaUsbDirect.init(binding.getApplicationContext());
        synchronized (VelaEnginePlugin.class) {
            if (loaded) return;
            try {
                System.loadLibrary("vela_engine_bridge");
                nativeInit();
                loaded = true;
            } catch (UnsatisfiedLinkError e) {
                Log.w("Vela", "A hangmotor nem töltött be a JVM-be: " + e.getMessage());
            }
        }
    }

    @Override
    public void onDetachedFromEngine(FlutterPluginBinding binding) {}

    private static native void nativeInit();
}
