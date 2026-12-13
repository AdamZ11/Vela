package hu.vela.vela_engine;

import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.hardware.usb.UsbConstants;
import android.hardware.usb.UsbDevice;
import android.hardware.usb.UsbDeviceConnection;
import android.hardware.usb.UsbEndpoint;
import android.hardware.usb.UsbInterface;
import android.hardware.usb.UsbManager;
import android.os.Build;
import android.util.Log;

import java.util.ArrayList;
import java.util.List;

/**
 * A saját USB-meghajtó rendszeroldali része: megkeresi az USB hangeszközt (DAC), engedélyt kér
 * rá, megnyitja, és lefoglalja a hanginterfészeit (a rendszer hangmeghajtóját leválasztja
 * róluk). A motor (Rust) a fájlleíróval és a nyers leírókkal maga küldi az izokron adatot.
 * Elengedéskor a rendszer meghajtója visszakapja a DAC-ot.
 */
public final class VelaUsbDirect {
    private static final String TAG = "Vela";
    private static final String ACTION_PERMISSION = "hu.vela.USB_PERMISSION";
    private static Context context;
    private static UsbManager usb;
    private static UsbDeviceConnection connection;
    private static final List<UsbInterface> claimed = new ArrayList<>();
    /** A Vela használja-e most (a kimenetek listájához: a rendszer ilyenkor nem látja). */
    static volatile String openedName;

    private VelaUsbDirect() {}

    static void init(Context c) {
        context = c.getApplicationContext();
        usb = (UsbManager) context.getSystemService(Context.USB_SERVICE);
    }

    /** 0: nincs USB hangeszköz, 1: van, de engedély kell, 2: használható. */
    public static synchronized int state() {
        try {
            if (connection != null) return 2;
            UsbDevice d = find();
            if (d == null) return 0;
            return usb.hasPermission(d) ? 2 : 1;
        } catch (Throwable t) {
            Log.w(TAG, "USB-meghajtó: " + t);
            return 0;
        }
    }

    /** A DAC neve a felületre. */
    public static synchronized String name() {
        UsbDevice d = find();
        return d != null ? nameOf(d) : "USB DAC";
    }

    /** A gyártó neve (null, ha a DAC nem adja meg). */
    public static synchronized String manufacturer() {
        UsbDevice d = find();
        String m = d != null && Build.VERSION.SDK_INT >= 21 ? d.getManufacturerName() : null;
        return m != null && !m.trim().isEmpty() ? m.trim() : null;
    }

    static String nameOf(UsbDevice d) {
        String p = Build.VERSION.SDK_INT >= 21 ? d.getProductName() : null;
        if (p != null && !p.trim().isEmpty()) return p.trim();
        String m = Build.VERSION.SDK_INT >= 21 ? d.getManufacturerName() : null;
        return m != null && !m.trim().isEmpty() ? m.trim() + " USB DAC" : "USB DAC";
    }

    /** A rendszer engedélykérő ablaka. */
    public static synchronized void requestPermission() {
        try {
            UsbDevice d = find();
            if (d == null || usb.hasPermission(d)) return;
            int flags = Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0;
            Intent intent = new Intent(ACTION_PERMISSION).setPackage(context.getPackageName());
            usb.requestPermission(d, PendingIntent.getBroadcast(context, 0, intent, flags));
        } catch (Throwable t) {
            Log.w(TAG, "USB-meghajtó engedélykérés: " + t);
        }
    }

    /** Megnyitás és a hanginterfészek lefoglalása; a fájlleíró, vagy -1. */
    public static synchronized int open() {
        try {
            if (connection != null) return connection.getFileDescriptor();
            UsbDevice d = find();
            if (d == null || !usb.hasPermission(d)) return -1;
            UsbDeviceConnection c = usb.openDevice(d);
            if (c == null) return -1;
            List<Integer> done = new ArrayList<>();
            for (int i = 0; i < d.getInterfaceCount(); i++) {
                UsbInterface intf = d.getInterface(i);
                boolean audio = intf.getInterfaceClass() == UsbConstants.USB_CLASS_AUDIO
                        && (intf.getInterfaceSubclass() == 1 || intf.getInterfaceSubclass() == 2);
                if (!audio || done.contains(intf.getId())) continue;
                if (!c.claimInterface(intf, true)) {
                    Log.w(TAG, "USB-meghajtó: a(z) " + intf.getId() + ". interfész nem foglalható le");
                    for (UsbInterface x : claimed) c.releaseInterface(x);
                    claimed.clear();
                    c.close();
                    return -1;
                }
                claimed.add(intf);
                done.add(intf.getId());
            }
            connection = c;
            openedName = nameOf(d);
            return c.getFileDescriptor();
        } catch (Throwable t) {
            Log.w(TAG, "USB-meghajtó megnyitás: " + t);
            return -1;
        }
    }

    /** A nyers leírók (eszköz + aktív konfiguráció). */
    public static synchronized byte[] descriptors() {
        return connection != null ? connection.getRawDescriptors() : null;
    }

    /** Elengedés: a rendszer hangmeghajtója visszakapja a DAC-ot. */
    public static synchronized void close() {
        try {
            if (connection != null) {
                for (UsbInterface x : claimed) connection.releaseInterface(x);
                connection.close();
            }
        } catch (Throwable t) {
            Log.w(TAG, "USB-meghajtó lezárás: " + t);
        }
        claimed.clear();
        connection = null;
        openedName = null;
    }

    /** Az első csatlakoztatott eszköz, amelynek van hangkimenete (AudioStreaming + OUT végpont). */
    private static UsbDevice find() {
        if (usb == null) return null;
        for (UsbDevice d : usb.getDeviceList().values()) {
            for (int i = 0; i < d.getInterfaceCount(); i++) {
                UsbInterface intf = d.getInterface(i);
                if (intf.getInterfaceClass() != UsbConstants.USB_CLASS_AUDIO || intf.getInterfaceSubclass() != 2) continue;
                for (int e = 0; e < intf.getEndpointCount(); e++) {
                    UsbEndpoint ep = intf.getEndpoint(e);
                    if (ep.getType() == UsbConstants.USB_ENDPOINT_XFER_ISOC && ep.getDirection() == UsbConstants.USB_DIR_OUT) return d;
                }
            }
        }
        return null;
    }
}
