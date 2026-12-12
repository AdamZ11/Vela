package hu.vela.app

import android.content.Context
import android.net.wifi.WifiManager
import android.os.Build
import com.ryanheise.audioservice.AudioServiceActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel

/**
 * A médiaszolgáltatás (audio_service) közös Flutter-motorját használja, így a lejátszás a
 * háttérben is fut. A „hu.vela/system” csatorna: az eszköz neve és a multicast-zár a
 * szerverkereséshez (Androidon e nélkül a rendszer eldobja az mDNS-csomagokat).
 */
class MainActivity : AudioServiceActivity() {
    private var multicast: WifiManager.MulticastLock? = null

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, "hu.vela/system").setMethodCallHandler { call, result ->
            when (call.method) {
                "deviceName" -> {
                    val maker = Build.MANUFACTURER.replaceFirstChar { it.uppercase() }
                    val model = Build.MODEL
                    result.success(if (model.startsWith(maker, ignoreCase = true)) model else "$maker $model")
                }
                "sdkInt" -> result.success(Build.VERSION.SDK_INT)
                "multicast" -> {
                    setMulticast(call.arguments == true)
                    result.success(null)
                }
                else -> result.notImplemented()
            }
        }
    }

    private fun setMulticast(on: Boolean) {
        if (on && multicast == null) {
            val wifi = applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
            multicast = wifi.createMulticastLock("vela-mdns").apply {
                setReferenceCounted(false)
                acquire()
            }
        } else if (!on) {
            multicast?.release()
            multicast = null
        }
    }

    override fun onDestroy() {
        setMulticast(false)
        super.onDestroy()
    }
}
