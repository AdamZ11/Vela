// Vela: vékony C-felület az ASIO SDK fölött, hogy a Rust kód hívhassa.
//
// Az SDK nincs a repóban: a build.rs a VELA_ASIO_SDK mappából fordítja hozzá (common/asio.cpp,
// host/asiodrivers.cpp, host/pc/asiolist.cpp). Egyszerre egy meghajtó lehet betöltve (az SDK
// így működik); minden hívás ugyanarról a szálról jön (a Rust oldali ASIO-szálról), a
// visszahívások viszont a meghajtó saját szálán futnak.

#include <windows.h>
#include <string.h>

#include "asiosys.h"
#include "asio.h"
#include "asiodrivers.h"

extern AsioDrivers* asioDrivers;
bool loadAsioDriver(char* name);

typedef void (*vela_asio_fill_fn)(void* user, ASIOInt32 index);
typedef void (*vela_asio_event_fn)(void* user, ASIOInt32 what);

// Események a Rust oldalnak.
enum { VELA_ASIO_RATE_CHANGED = 1, VELA_ASIO_RESET = 2, VELA_ASIO_OVERLOAD = 3 };

static const int kMaxChannels = 32;
static ASIOBufferInfo g_buffers[kMaxChannels];
static ASIOInt32 g_channels = 0;
static ASIOCallbacks g_callbacks;
static ASIODriverInfo g_info;
static vela_asio_fill_fn g_fill = nullptr;
static vela_asio_event_fn g_event = nullptr;
static void* g_user = nullptr;
static bool g_output_ready = false;
static bool g_loaded = false;

static void copy_str(char* dst, int len, const char* src) {
    if (!dst || len <= 0) return;
    strncpy(dst, src ? src : "", (size_t)len - 1);
    dst[len - 1] = 0;
}

static void on_buffer_switch(ASIOInt32 index, ASIOBool) {
    if (g_fill) g_fill(g_user, index);
    // A meghajtó így rögtön tudja, hogy kész a puffer (kisebb késleltetés, kevesebb akadás).
    if (g_output_ready) ASIOOutputReady();
}

static ASIOTime* on_buffer_switch_time_info(ASIOTime* params, ASIOInt32 index, ASIOBool direct) {
    on_buffer_switch(index, direct);
    return params;
}

static void on_rate_changed(ASIOSampleRate) {
    if (g_event) g_event(g_user, VELA_ASIO_RATE_CHANGED);
}

static ASIOInt32 on_message(ASIOInt32 selector, ASIOInt32 value, void*, double*) {
    switch (selector) {
    case kAsioSelectorSupported:
        return (value == kAsioResetRequest || value == kAsioEngineVersion || value == kAsioResyncRequest ||
                value == kAsioLatenciesChanged || value == kAsioSupportsTimeInfo || value == kAsioOverload)
                   ? 1
                   : 0;
    case kAsioEngineVersion:
        return 2;
    case kAsioResetRequest:
        if (g_event) g_event(g_user, VELA_ASIO_RESET);
        return 1;
    case kAsioResyncRequest:
    case kAsioLatenciesChanged:
        return 1;
    case kAsioSupportsTimeInfo:
        return 0;  // az egyszerű bufferSwitch elég
    case kAsioOverload:
        if (g_event) g_event(g_user, VELA_ASIO_OVERLOAD);
        return 1;
    }
    return 0;
}

extern "C" {

// A hívó szál COM-inicializálása (a meghajtók COM-objektumok).
int vela_asio_thread_init() {
    HRESULT hr = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    return SUCCEEDED(hr) ? 0 : (int)hr;
}

// A telepített meghajtók nevei '\n'-nel elválasztva; a darabszámot adja vissza.
int vela_asio_driver_names(char* buf, int len) {
    AsioDrivers drivers;
    char* names[kMaxChannels];
    char storage[kMaxChannels][64];
    for (int i = 0; i < kMaxChannels; i++) names[i] = storage[i];
    int n = (int)drivers.getDriverNames(names, kMaxChannels);
    if (buf && len > 0) {
        buf[0] = 0;
        size_t used = 0;
        for (int i = 0; i < n; i++) {
            size_t l = strlen(names[i]);
            if (used + l + 2 > (size_t)len) break;
            if (i > 0) buf[used++] = '\n';
            memcpy(buf + used, names[i], l);
            used += l;
            buf[used] = 0;
        }
    }
    return n;
}

// Meghajtó betöltése és indítása. Hibánál az üzenet az `err`-be kerül.
int vela_asio_open(const char* name, char* err, int errlen) {
    char copy[64];
    copy_str(copy, sizeof(copy), name);
    if (!loadAsioDriver(copy)) {
        copy_str(err, errlen, "A meghajtó nem tölthető be.");
        return ASE_NotPresent;
    }
    memset(&g_info, 0, sizeof(g_info));
    g_info.asioVersion = 2;
    g_info.sysRef = GetDesktopWindow();
    ASIOError e = ASIOInit(&g_info);
    if (e != ASE_OK) {
        copy_str(err, errlen, g_info.errorMessage);
        if (asioDrivers) asioDrivers->removeCurrentDriver();
        return e;
    }
    g_loaded = true;
    return ASE_OK;
}

void vela_asio_close() {
    if (!g_loaded) return;
    ASIOExit();
    if (asioDrivers) asioDrivers->removeCurrentDriver();
    g_loaded = false;
}

int vela_asio_output_channels(int* out) {
    ASIOInt32 in = 0, o = 0;
    ASIOError e = ASIOGetChannels(&in, &o);
    *out = (int)o;
    return e;
}

int vela_asio_can_rate(double rate) { return ASIOCanSampleRate(rate); }
int vela_asio_set_rate(double rate) { return ASIOSetSampleRate(rate); }
int vela_asio_get_rate(double* rate) { return ASIOGetSampleRate(rate); }

int vela_asio_buffer_size(int* min, int* max, int* preferred, int* granularity) {
    ASIOInt32 a = 0, b = 0, c = 0, d = 0;
    ASIOError e = ASIOGetBufferSize(&a, &b, &c, &d);
    *min = a;
    *max = b;
    *preferred = c;
    *granularity = d;
    return e;
}

// Egy kimeneti csatorna mintatípusa (ASIOSampleType) és neve.
int vela_asio_channel_info(int channel, int* type, char* name, int namelen) {
    ASIOChannelInfo info;
    memset(&info, 0, sizeof(info));
    info.channel = channel;
    info.isInput = ASIOFalse;
    ASIOError e = ASIOGetChannelInfo(&info);
    *type = (int)info.type;
    copy_str(name, namelen, info.name);
    return e;
}

// DSD (1) vagy PCM (0) mód. Csak a pufferek létrehozása előtt.
int vela_asio_set_dsd(int dsd) {
    ASIOIoFormat f;
    memset(&f, 0, sizeof(f));
    f.FormatType = dsd ? kASIODSDFormat : kASIOPCMFormat;
    return ASIOFuture(kAsioSetIoFormat, &f) == ASE_SUCCESS ? 1 : 0;
}

int vela_asio_can_dsd() {
    ASIOIoFormat f;
    memset(&f, 0, sizeof(f));
    f.FormatType = kASIODSDFormat;
    return ASIOFuture(kAsioCanDoIoFormat, &f) == ASE_SUCCESS ? 1 : 0;
}

// Kimeneti pufferek az első `channels` csatornára, `frames` minta félpufferenként.
int vela_asio_create(int channels, int frames, vela_asio_fill_fn fill, vela_asio_event_fn event, void* user) {
    if (channels <= 0 || channels > kMaxChannels) return ASE_InvalidParameter;
    for (int i = 0; i < channels; i++) {
        g_buffers[i].isInput = ASIOFalse;
        g_buffers[i].channelNum = i;
        g_buffers[i].buffers[0] = g_buffers[i].buffers[1] = nullptr;
    }
    g_fill = fill;
    g_event = event;
    g_user = user;
    g_callbacks.bufferSwitch = on_buffer_switch;
    g_callbacks.sampleRateDidChange = on_rate_changed;
    g_callbacks.asioMessage = on_message;
    g_callbacks.bufferSwitchTimeInfo = on_buffer_switch_time_info;
    ASIOError e = ASIOCreateBuffers(g_buffers, channels, frames, &g_callbacks);
    if (e != ASE_OK) {
        g_fill = nullptr;
        g_event = nullptr;
        g_user = nullptr;
        return e;
    }
    g_channels = channels;
    g_output_ready = ASIOOutputReady() == ASE_OK;
    return ASE_OK;
}

void* vela_asio_buffer(int channel, int index) {
    if (channel < 0 || channel >= g_channels || index < 0 || index > 1) return nullptr;
    return g_buffers[channel].buffers[index];
}

int vela_asio_output_latency(int* frames) {
    ASIOInt32 in = 0, out = 0;
    ASIOError e = ASIOGetLatencies(&in, &out);
    *frames = (int)out;
    return e;
}

int vela_asio_start() { return ASIOStart(); }
int vela_asio_stop() { return ASIOStop(); }

int vela_asio_dispose() {
    ASIOError e = ASIODisposeBuffers();
    g_channels = 0;
    g_fill = nullptr;
    g_event = nullptr;
    g_user = nullptr;
    return e;
}

}  // extern "C"
