// Measures the original 32-bit OpenAL backend (Creative router + wrap_oal, "Generic Software"):
// plays EFX low-pass (AL_LOWPASS_GAINHF) and AL_PITCH test signals and records only its own
// output by WASAPI process loopback; tools/analyse_openal_backend_probe.py reads the result.
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <mmsystem.h>
#include <audioclient.h>
#include <audioclientactivationparams.h>
#include <audiopolicy.h>
#include <mmdeviceapi.h>
#include <wrl.h>
#include <algorithm>
#include <atomic>
#include <cstdarg>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <stdexcept>
#include <string>
#include <thread>
#include <vector>
using Microsoft::WRL::ComPtr;
using namespace Microsoft::WRL;

// ---------------------------------------------------------------- OpenAL entry points
using ALCdev = void;
using ALCctx = void;
typedef ALCdev*(__cdecl* PalcOpenDevice)(const char*);
typedef char(__cdecl* PalcCloseDevice)(ALCdev*);
typedef ALCctx*(__cdecl* PalcCreateContext)(ALCdev*, const int*);
typedef char(__cdecl* PalcMakeContextCurrent)(ALCctx*);
typedef void(__cdecl* PalcDestroyContext)(ALCctx*);
typedef const char*(__cdecl* PalcGetString)(ALCdev*, int);
typedef char(__cdecl* PalcIsExtensionPresent)(ALCdev*, const char*);
typedef void(__cdecl* PalcGetIntegerv)(ALCdev*, int, int, int*);
typedef int(__cdecl* PalcGetError)(ALCdev*);
typedef const char*(__cdecl* PalGetString)(int);
typedef int(__cdecl* PalGetError)();
typedef void(__cdecl* PalGenObjects)(int, unsigned*);
typedef void(__cdecl* PalDelObjects)(int, const unsigned*);
typedef void(__cdecl* PalBufferData)(unsigned, int, const void*, int, int);
typedef void(__cdecl* PalSourcei)(unsigned, int, int);
typedef void(__cdecl* PalSourcef)(unsigned, int, float);
typedef void(__cdecl* PalSource3f)(unsigned, int, float, float, float);
typedef void(__cdecl* PalGetSourcei)(unsigned, int, int*);
typedef void(__cdecl* PalSourceOp)(unsigned);
typedef void(__cdecl* PalListener3f)(int, float, float, float);
typedef void(__cdecl* PalListenerfv)(int, const float*);
typedef void(__cdecl* PalListenerf)(int, float);
typedef void(__cdecl* PalInt)(int);
typedef void(__cdecl* PalFloat)(float);
typedef void*(__cdecl* PalGetProcAddress)(const char*);
typedef void(__cdecl* PalFilteri)(unsigned, int, int);
typedef void(__cdecl* PalFilterf)(unsigned, int, float);
typedef void(__cdecl* PalGetFilterf)(unsigned, int, float*);

constexpr int ALC_DEFAULT_DEVICE_SPECIFIER = 0x1004, ALC_DEVICE_SPECIFIER = 0x1005, ALC_EXTENSIONS = 0x1006,
              ALC_ATTRIBUTES_SIZE = 0x1002, ALC_ALL_ATTRIBUTES = 0x1003, ALC_FREQUENCY = 0x1007, ALC_REFRESH = 0x1008,
              ALC_ALL_DEVICES_SPECIFIER = 0x1013, ALC_EFX_MAJOR_VERSION = 0x20001, ALC_EFX_MINOR_VERSION = 0x20002,
              ALC_MAX_AUXILIARY_SENDS = 0x20003;
constexpr int AL_SOURCE_RELATIVE = 0x202, AL_PITCH = 0x1003, AL_POSITION = 0x1004, AL_VELOCITY = 0x1006, AL_LOOPING = 0x1007,
              AL_BUFFER = 0x1009, AL_GAIN = 0x100A, AL_ORIENTATION = 0x100F, AL_REFERENCE_DISTANCE = 0x1020,
              AL_ROLLOFF_FACTOR = 0x1021, AL_FORMAT_MONO16 = 0x1101, AL_VENDOR = 0xB001, AL_VERSION = 0xB002,
              AL_RENDERER = 0xB003, AL_EXTENSIONS = 0xB004, AL_NONE = 0;
constexpr int AL_FILTER_TYPE = 0x8001, AL_FILTER_LOWPASS = 1, AL_LOWPASS_GAIN = 1, AL_LOWPASS_GAINHF = 2,
              AL_DIRECT_FILTER = 0x20005;

struct AL {
    HMODULE dll = nullptr;
    PalcOpenDevice alcOpenDevice{}; PalcCloseDevice alcCloseDevice{}; PalcCreateContext alcCreateContext{};
    PalcMakeContextCurrent alcMakeContextCurrent{}; PalcDestroyContext alcDestroyContext{}; PalcGetString alcGetString{};
    PalcIsExtensionPresent alcIsExtensionPresent{}; PalcGetIntegerv alcGetIntegerv{}; PalcGetError alcGetError{};
    PalGetString alGetString{}; PalGetError alGetError{}; PalGenObjects alGenSources{}, alGenBuffers{};
    PalDelObjects alDeleteSources{}, alDeleteBuffers{}; PalBufferData alBufferData{}; PalSourcei alSourcei{};
    PalSourcef alSourcef{}; PalSource3f alSource3f{}; PalGetSourcei alGetSourcei{}; PalSourceOp alSourcePlay{}, alSourceStop{};
    PalListener3f alListener3f{}; PalListenerfv alListenerfv{}; PalListenerf alListenerf{}; PalInt alDistanceModel{};
    PalFloat alDopplerFactor{}; PalGetProcAddress alGetProcAddress{};
    PalGenObjects alGenFilters{}; PalDelObjects alDeleteFilters{}; PalFilteri alFilteri{}; PalFilterf alFilterf{};
    PalGetFilterf alGetFilterf{};
    template <class T> void get(T& f, const char* name) {
        f = reinterpret_cast<T>(reinterpret_cast<void*>(GetProcAddress(dll, name)));
        if (!f) throw std::runtime_error(std::string("missing export ") + name);
    }
    template <class T> bool ext(T& f, const char* name) {
        f = reinterpret_cast<T>(alGetProcAddress(name));
        return f != nullptr;
    }
};

// ---------------------------------------------------------------- logging
static FILE* g_log = nullptr;
static void logf(const char* fmt, ...) {
    va_list a;
    va_start(a, fmt);
    char line[4096];
    vsnprintf(line, sizeof line, fmt, a);
    va_end(a);
    std::fputs(line, stdout);
    if (g_log) { std::fputs(line, g_log); std::fflush(g_log); }
}
static void check(HRESULT hr, const char* what) {
    if (FAILED(hr)) {
        char m[256];
        std::snprintf(m, sizeof m, "%s failed 0x%08lx", what, static_cast<unsigned long>(hr));
        throw std::runtime_error(m);
    }
}

// ---------------------------------------------------------------- process loopback capture
class Activation final : public RuntimeClass<RuntimeClassFlags<ClassicCom>, IActivateAudioInterfaceCompletionHandler, FtmBase> {
public:
    HANDLE ready = CreateEventW(nullptr, FALSE, FALSE, nullptr);
    HRESULT result = E_PENDING;
    ComPtr<IAudioClient> client;
    ~Activation() { if (ready) CloseHandle(ready); }
    HRESULT STDMETHODCALLTYPE ActivateCompleted(IActivateAudioInterfaceAsyncOperation* operation) override {
        HRESULT status = E_UNEXPECTED;
        ComPtr<IUnknown> unknown;
        result = operation->GetActivateResult(&status, &unknown);
        if (SUCCEEDED(result)) result = status;
        if (SUCCEEDED(result)) result = unknown.As(&client);
        SetEvent(ready);
        return S_OK;
    }
};

struct Capture {
    ComPtr<IAudioClient> client;
    ComPtr<IAudioCaptureClient> cap;
    HANDLE event = nullptr;
    bool is_float = true;
    std::vector<float> data;  // interleaved stereo, 48 kHz
    std::atomic<uint64_t> frames{0};
    std::atomic<bool> stop{false};
    uint32_t discontinuities = 0, packets = 0;
    std::string error;
    std::thread worker;
    ~Capture() { stop.store(true); if (worker.joinable()) worker.join(); }

    void start() {
        auto activation = Make<Activation>();
        AUDIOCLIENT_ACTIVATION_PARAMS p{};
        p.ActivationType = AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK;
        p.ProcessLoopbackParams.TargetProcessId = GetCurrentProcessId();
        p.ProcessLoopbackParams.ProcessLoopbackMode = PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE;
        PROPVARIANT v{};
        v.vt = VT_BLOB;
        v.blob.cbSize = sizeof(p);
        v.blob.pBlobData = reinterpret_cast<BYTE*>(&p);
        ComPtr<IActivateAudioInterfaceAsyncOperation> op;
        check(ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, __uuidof(IAudioClient), &v, activation.Get(), &op), "process loopback activation");
        if (WaitForSingleObject(activation->ready, 5000) != WAIT_OBJECT_0) throw std::runtime_error("activation timeout");
        check(activation->result, "activation result");
        client = activation->client;
        WAVEFORMATEX f{};
        f.wFormatTag = WAVE_FORMAT_IEEE_FLOAT; f.nChannels = 2; f.nSamplesPerSec = 48000; f.wBitsPerSample = 32;
        f.nBlockAlign = 8; f.nAvgBytesPerSec = 48000 * 8;
        const DWORD flags = AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM;
        HRESULT hr = client->Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 0, 0, &f, nullptr);
        if (FAILED(hr)) {
            logf("capture float32 init failed 0x%08lx, retrying pcm16\n", static_cast<unsigned long>(hr));
            // A failed Initialize leaves the client unusable: activate again.
            auto again = Make<Activation>();
            ComPtr<IActivateAudioInterfaceAsyncOperation> op2;
            check(ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, __uuidof(IAudioClient), &v, again.Get(), &op2), "process loopback activation 2");
            if (WaitForSingleObject(again->ready, 5000) != WAIT_OBJECT_0) throw std::runtime_error("activation timeout 2");
            check(again->result, "activation result 2");
            client = again->client;
            f.wFormatTag = WAVE_FORMAT_PCM; f.wBitsPerSample = 16; f.nBlockAlign = 4; f.nAvgBytesPerSec = 48000 * 4;
            check(client->Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 0, 0, &f, nullptr), "capture pcm16 init");
            is_float = false;
        }
        check(client->GetService(IID_PPV_ARGS(&cap)), "capture service");
        event = CreateEventW(nullptr, FALSE, FALSE, nullptr);
        check(client->SetEventHandle(event), "capture event");
        data.reserve(size_t(48000) * 2 * 200);
        check(client->Start(), "capture start");
        logf("capture started pid=%lu format=%s rate=48000 channels=2\n", GetCurrentProcessId(), is_float ? "float32" : "pcm16");
        worker = std::thread([this] { loop(); });
    }
    void loop() {
        try {
            check(CoInitializeEx(nullptr, COINIT_MULTITHREADED), "capture thread COM");
            while (!stop.load()) {
                WaitForSingleObject(event, 200);
                UINT32 available = 0;
                check(cap->GetNextPacketSize(&available), "packet size");
                while (available) {
                    BYTE* d = nullptr; UINT32 n = 0; DWORD fl = 0; UINT64 pos = 0, qpc = 0;
                    check(cap->GetBuffer(&d, &n, &fl, &pos, &qpc), "get buffer");
                    if (data.size() + size_t(n) * 2 > size_t(48000) * 2 * 400) { cap->ReleaseBuffer(n); throw std::runtime_error("capture bound exceeded"); }
                    size_t old = data.size();
                    data.resize(old + size_t(n) * 2, 0.f);
                    if (!(fl & AUDCLNT_BUFFERFLAGS_SILENT) && d) {
                        if (is_float) std::memcpy(data.data() + old, d, size_t(n) * 8);
                        else {
                            auto s = reinterpret_cast<const int16_t*>(d);
                            for (size_t i = 0; i < size_t(n) * 2; ++i) data[old + i] = float(s[i]) / 32768.f;
                        }
                    }
                    if (fl & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY) ++discontinuities;
                    ++packets;
                    check(cap->ReleaseBuffer(n), "release buffer");
                    frames.fetch_add(n);
                    check(cap->GetNextPacketSize(&available), "next packet");
                }
            }
            CoUninitialize();
        } catch (const std::exception& e) {
            error = e.what();
        }
    }
    void finish() {
        stop.store(true);
        if (worker.joinable()) worker.join();
        client->Stop();
        if (event) CloseHandle(event);
    }
    // RMS of the mean of both channels over capture frames [a, b).
    double rms(uint64_t a, uint64_t b) const {
        b = std::min<uint64_t>(b, data.size() / 2);
        if (b <= a) return 0;
        double s = 0;
        for (size_t i = size_t(a); i < size_t(b); ++i) { double m = 0.5 * (data[2 * i] + data[2 * i + 1]); s += m * m; }
        return std::sqrt(s / double(b - a));
    }
};

// ---------------------------------------------------------------- own audio session mute
static int set_own_mute(bool mute) {
    ComPtr<IMMDeviceEnumerator> en;
    if (FAILED(CoCreateInstance(__uuidof(MMDeviceEnumerator), nullptr, CLSCTX_ALL, IID_PPV_ARGS(&en)))) return -1;
    ComPtr<IMMDeviceCollection> col;
    if (FAILED(en->EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE, &col))) return -1;
    UINT n = 0;
    col->GetCount(&n);
    int hit = 0;
    const DWORD me = GetCurrentProcessId();
    for (UINT i = 0; i < n; ++i) {
        ComPtr<IMMDevice> dev;
        if (FAILED(col->Item(i, &dev))) continue;
        ComPtr<IAudioSessionManager2> mgr;
        if (FAILED(dev->Activate(__uuidof(IAudioSessionManager2), CLSCTX_ALL, nullptr, reinterpret_cast<void**>(mgr.GetAddressOf())))) continue;
        ComPtr<IAudioSessionEnumerator> se;
        if (FAILED(mgr->GetSessionEnumerator(&se))) continue;
        int c = 0;
        se->GetCount(&c);
        for (int j = 0; j < c; ++j) {
            ComPtr<IAudioSessionControl> ctl;
            if (FAILED(se->GetSession(j, &ctl))) continue;
            ComPtr<IAudioSessionControl2> c2;
            if (FAILED(ctl.As(&c2))) continue;
            DWORD pid = 0;
            c2->GetProcessId(&pid);
            if (pid != me) continue;
            ComPtr<ISimpleAudioVolume> vol;
            if (SUCCEEDED(ctl.As(&vol)) && SUCCEEDED(vol->SetMute(mute ? TRUE : FALSE, nullptr))) ++hit;
        }
    }
    return hit;
}

// ---------------------------------------------------------------- helpers
static LARGE_INTEGER g_freq;
static double now_s() { LARGE_INTEGER t; QueryPerformanceCounter(&t); return double(t.QuadPart) / double(g_freq.QuadPart); }
static void wait_until(double t) {
    for (;;) {
        double left = now_s() - t;
        if (left >= 0) return;
        if (-left > 0.003) Sleep(DWORD((-left - 0.002) * 1000));
    }
}
static void put(std::vector<unsigned char>& b, uint32_t v, int n) { for (int i = 0; i < n; ++i) b.push_back(static_cast<unsigned char>((v >> (8 * i)) & 0xFF)); }

constexpr int SOURCE_RATE = 40000;  // GRID's engine banks are 40 kHz (docs/AUDIO_RESEARCH.md)

static std::vector<int16_t> make_sine(double hz, double amp, int seconds) {
    std::vector<int16_t> v(size_t(SOURCE_RATE) * seconds);
    for (size_t i = 0; i < v.size(); ++i)
        v[i] = static_cast<int16_t>(std::lround(32767.0 * amp * std::sin(2 * 3.14159265358979323846 * hz * double(i) / SOURCE_RATE)));
    return v;
}
static std::vector<int16_t> make_noise(int seconds) {
    std::vector<int16_t> v(size_t(SOURCE_RATE) * seconds);
    uint64_t s = 0x9E3779B97F4A7C15ull;
    for (auto& x : v) {
        double g = 0;  // sum of 4 uniforms: near-Gaussian, sd 0.577
        for (int k = 0; k < 4; ++k) { s = s * 6364136223846793005ull + 1442695040888963407ull; g += double(s >> 11) / 9007199254740992.0 - 0.5; }
        double y = g * 0.25 / 0.57735;
        y = std::clamp(y, -0.99, 0.99);
        x = static_cast<int16_t>(std::lround(32767.0 * y));
    }
    return v;
}

struct Segment { std::string name, kind; double param, pitch, gain_hf, seconds; uint64_t cap_play, cap_stop; double t_play; };

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) { std::fprintf(stderr, "usage: probe-openal-backend local\\audio\\backend-probe-YYYYMMDD\n"); return 2; }
    std::wstring out = argv[1];
    if (out.find(L"local\\audio\\backend-probe-") == std::wstring::npos) { std::fprintf(stderr, "output must be under local\\audio\\backend-probe-*\n"); return 2; }
    CreateDirectoryW(out.c_str(), nullptr);
    _wfopen_s(&g_log, (out + L"\\probe.log").c_str(), L"w");
    QueryPerformanceFrequency(&g_freq);
    timeBeginPeriod(1);
    Capture capture;
    AL al;
    ALCdev* dev = nullptr; ALCctx* ctx = nullptr;
    int muted_sessions = 0;
    try {
        check(CoInitializeEx(nullptr, COINIT_MULTITHREADED), "COM");
        capture.start();

        al.dll = LoadLibraryW(L"C:\\Windows\\SysWOW64\\OpenAL32.dll");
        if (!al.dll) throw std::runtime_error("LoadLibrary SysWOW64\\OpenAL32.dll failed");
        al.get(al.alcOpenDevice, "alcOpenDevice"); al.get(al.alcCloseDevice, "alcCloseDevice");
        al.get(al.alcCreateContext, "alcCreateContext"); al.get(al.alcMakeContextCurrent, "alcMakeContextCurrent");
        al.get(al.alcDestroyContext, "alcDestroyContext"); al.get(al.alcGetString, "alcGetString");
        al.get(al.alcIsExtensionPresent, "alcIsExtensionPresent"); al.get(al.alcGetIntegerv, "alcGetIntegerv");
        al.get(al.alcGetError, "alcGetError"); al.get(al.alGetString, "alGetString"); al.get(al.alGetError, "alGetError");
        al.get(al.alGenSources, "alGenSources"); al.get(al.alGenBuffers, "alGenBuffers");
        al.get(al.alDeleteSources, "alDeleteSources"); al.get(al.alDeleteBuffers, "alDeleteBuffers");
        al.get(al.alBufferData, "alBufferData"); al.get(al.alSourcei, "alSourcei"); al.get(al.alSourcef, "alSourcef");
        al.get(al.alSource3f, "alSource3f"); al.get(al.alGetSourcei, "alGetSourcei"); al.get(al.alSourcePlay, "alSourcePlay");
        al.get(al.alSourceStop, "alSourceStop"); al.get(al.alListener3f, "alListener3f"); al.get(al.alListenerfv, "alListenerfv");
        al.get(al.alListenerf, "alListenerf"); al.get(al.alDistanceModel, "alDistanceModel");
        al.get(al.alDopplerFactor, "alDopplerFactor"); al.get(al.alGetProcAddress, "alGetProcAddress");

        auto list = [&](int what, const char* label) {
            const char* p = al.alcGetString(nullptr, what);
            if (!p) { logf("%s: (null)\n", label); return; }
            while (*p) { logf("%s: %s\n", label, p); p += std::strlen(p) + 1; }
        };
        list(ALC_DEVICE_SPECIFIER, "alc_device");
        if (al.alcIsExtensionPresent(nullptr, "ALC_ENUMERATE_ALL_EXT")) list(ALC_ALL_DEVICES_SPECIFIER, "alc_all_device");
        { const char* d = al.alcGetString(nullptr, ALC_DEFAULT_DEVICE_SPECIFIER); logf("alc_default_device: %s\n", d ? d : "(null)"); }

        dev = al.alcOpenDevice("Generic Software");
        if (dev) logf("opened_request: Generic Software\n");
        else { logf("opened_request: Generic Software FAILED, falling back to default\n"); dev = al.alcOpenDevice(nullptr); }
        if (!dev) throw std::runtime_error("alcOpenDevice failed");
        logf("opened_device: %s\n", al.alcGetString(dev, ALC_DEVICE_SPECIFIER));
        ctx = al.alcCreateContext(dev, nullptr);
        if (!ctx || !al.alcMakeContextCurrent(ctx)) throw std::runtime_error("context failed");
        logf("al_vendor: %s\nal_version: %s\nal_renderer: %s\nal_extensions: %s\nalc_extensions: %s\n",
             al.alGetString(AL_VENDOR), al.alGetString(AL_VERSION), al.alGetString(AL_RENDERER), al.alGetString(AL_EXTENSIONS),
             al.alcGetString(dev, ALC_EXTENSIONS));
        {
            wchar_t path[MAX_PATH] = L"";
            HMODULE w = GetModuleHandleW(L"wrap_oal.dll");
            if (w) GetModuleFileNameW(w, path, MAX_PATH);
            logf("wrap_oal_loaded: %ls\n", w ? path : L"(not loaded)");
        }
        int nattr = 0;
        al.alcGetIntegerv(dev, ALC_ATTRIBUTES_SIZE, 1, &nattr);
        if (nattr > 0 && nattr < 256) {
            std::vector<int> attrs(size_t(nattr), 0);
            al.alcGetIntegerv(dev, ALC_ALL_ATTRIBUTES, nattr, attrs.data());
            std::string s;
            for (int v : attrs) s += std::to_string(v) + " ";
            logf("alc_all_attributes(%d): %s\n", nattr, s.c_str());
        }
        for (auto [k, label] : {std::pair{ALC_FREQUENCY, "alc_frequency"}, std::pair{ALC_REFRESH, "alc_refresh"},
                                std::pair{ALC_EFX_MAJOR_VERSION, "alc_efx_major"}, std::pair{ALC_EFX_MINOR_VERSION, "alc_efx_minor"},
                                std::pair{ALC_MAX_AUXILIARY_SENDS, "alc_max_aux_sends"}}) {
            int v = -1;
            al.alcGetError(dev);
            al.alcGetIntegerv(dev, k, 1, &v);
            logf("%s: %d (alc_error %d)\n", label, v, al.alcGetError(dev));
        }
        bool efx = al.alcIsExtensionPresent(dev, "ALC_EXT_EFX") != 0;
        logf("ALC_EXT_EFX: %d\n", efx ? 1 : 0);
        if (!efx) throw std::runtime_error("ALC_EXT_EFX not present on the opened device");
        if (!al.ext(al.alGenFilters, "alGenFilters") || !al.ext(al.alDeleteFilters, "alDeleteFilters") ||
            !al.ext(al.alFilteri, "alFilteri") || !al.ext(al.alFilterf, "alFilterf") || !al.ext(al.alGetFilterf, "alGetFilterf"))
            throw std::runtime_error("EFX filter entry points missing");

        al.alDopplerFactor(0.f);
        al.alDistanceModel(AL_NONE);
        al.alListener3f(AL_POSITION, 0, 0, 0);
        al.alListener3f(AL_VELOCITY, 0, 0, 0);
        const float orient[6] = {0, 0, -1, 0, 1, 0};
        al.alListenerfv(AL_ORIENTATION, orient);
        al.alListenerf(AL_GAIN, 1.f);
        unsigned src = 0;
        al.alGenSources(1, &src);
        al.alSourcei(src, AL_SOURCE_RELATIVE, 1);
        al.alSource3f(src, AL_POSITION, 0, 0, -1);
        al.alSource3f(src, AL_VELOCITY, 0, 0, 0);
        al.alSourcef(src, AL_ROLLOFF_FACTOR, 0.f);
        al.alSourcef(src, AL_REFERENCE_DISTANCE, 1.f);
        al.alSourcei(src, AL_LOOPING, 1);
        unsigned filter = 0;
        al.alGenFilters(1, &filter);
        al.alFilteri(filter, AL_FILTER_TYPE, AL_FILTER_LOWPASS);
        al.alFilterf(filter, AL_LOWPASS_GAIN, 1.f);
        logf("setup al_error: %d\n", al.alGetError());

        enum { SILENCE, NOISE, SINE1K, SINE15K, NBUF };
        unsigned buf[NBUF]{};
        al.alGenBuffers(NBUF, buf);
        auto load = [&](unsigned b, const std::vector<int16_t>& v) {
            al.alBufferData(b, AL_FORMAT_MONO16, v.data(), static_cast<int>(v.size() * 2), SOURCE_RATE);
        };
        load(buf[SILENCE], std::vector<int16_t>(SOURCE_RATE, 0));
        load(buf[NOISE], make_noise(5));
        load(buf[SINE1K], make_sine(1000, 0.9, 1));
        load(buf[SINE15K], make_sine(15000, 0.9, 1));
        logf("buffers al_error: %d source_rate=%d format=mono16\n", al.alGetError(), SOURCE_RATE);

        std::vector<Segment> segs;
        auto play = [&](const char* name, const char* kind, double param, int b, float gain, float pitch, float gain_hf, double seconds) {
            al.alSourceStop(src);
            al.alSourcei(src, AL_BUFFER, static_cast<int>(buf[b]));
            al.alSourcef(src, AL_GAIN, gain);
            al.alSourcef(src, AL_PITCH, pitch);
            if (gain_hf < 0) al.alSourcei(src, AL_DIRECT_FILTER, 0);
            else {
                al.alFilterf(filter, AL_LOWPASS_GAINHF, gain_hf);
                al.alSourcei(src, AL_DIRECT_FILTER, static_cast<int>(filter));
            }
            Segment s{name, kind, param, pitch, gain_hf, seconds, capture.frames.load(), 0, now_s()};
            al.alSourcePlay(src);
            int e = al.alGetError();
            if (e) logf("segment %s al_error %d\n", name, e);
            return s;
        };

        // Session appears once the device streams: play silence, then mute.
        play("silence", "setup", 0, SILENCE, 1.f, 1.f, -1.f, 0);
        Sleep(400);
        for (int i = 0; i < 10 && muted_sessions <= 0; ++i) { muted_sessions = set_own_mute(true); if (muted_sessions <= 0) Sleep(100); }
        logf("mute_sessions_hit: %d\n", muted_sessions);
        bool muted = false;
        {
            Segment s = play("mutecheck", "mutecheck", 0, NOISE, 0.12f, 1.f, -1.f, 1.0);
            Sleep(1500);
            s.cap_stop = capture.frames.load();
            al.alSourceStop(src);
            double r = capture.rms(s.cap_play, s.cap_stop);
            logf("mutecheck capture_rms=%.6f (expected about 0.03 times the pan gain if not silenced)\n", r);
            muted = muted_sessions > 0 && r > 1e-3;
            segs.push_back(s);
            if (muted_sessions > 0 && !muted) { set_own_mute(false); logf("mute silenced the loopback: unmuted, short low-level run\n"); }
        }
        logf("mode: %s\n", muted ? "muted-full" : "unmuted-short");
        const float ng = muted ? 0.4f : 0.12f;    // noise RMS 0.1 vs 0.03 (-30 dBFS)
        const float sg = muted ? 0.4f : 0.035f;   // sine peak 0.36 vs 0.032 (-30 dBFS)
        const double fl = muted ? 4.0 : 2.0, pl = muted ? 2.0 : 1.0, nl = muted ? 3.0 : 1.5, gap = muted ? 0.4 : 0.25;
        auto run = [&](const char* name, const char* kind, double param, int b, float gain, float pitch, float gain_hf, double seconds) {
            Segment s = play(name, kind, param, b, gain, pitch, gain_hf, seconds);
            wait_until(s.t_play + seconds);
            s.cap_stop = capture.frames.load();
            al.alSourceStop(src);
            segs.push_back(s);
            wait_until(now_s() + gap);
        };
        // Filter: unfiltered reference, filter object at GAINHF 1, the game's distance curve, direct values.
        run("ref", "filter", -1, NOISE, ng, 1.f, -1.f, fl);
        run("hf1.000", "filter", 1.0, NOISE, ng, 1.f, 1.f, fl);
        for (double d : {0.0, 2.5, 5.0, 7.5, 10.0, 12.5, 15.0, 20.0, 25.0}) {
            double closeness = 1 - std::clamp(0.02 * d, 0.0, 1.0);
            double lin = std::pow(closeness, 8);
            double db = std::max(20 * std::log10(std::max(lin, 1e-30)), -48.0) - 3;
            float g = static_cast<float>(std::pow(10.0, std::min(db, 0.0) / 40));
            char n[64];
            std::snprintf(n, sizeof n, "d%.1f", d);
            logf("filter %s treble_db=%.3f gain_hf=%.6f\n", n, db, g);
            run(n, "filter_distance", d, NOISE, ng, 1.f, g, fl);
        }
        for (double g : {0.5, 0.25, 0.1, 0.05}) {
            char n[64];
            std::snprintf(n, sizeof n, "hf%.3f", g);
            run(n, "filter", g, NOISE, ng, 1.f, static_cast<float>(g), fl);
        }
        {   // read back what the filter object holds
            float back = -1;
            al.alFilterf(filter, AL_LOWPASS_GAINHF, 0.0531f);
            al.alGetFilterf(filter, AL_LOWPASS_GAINHF, &back);
            logf("filter readback gain_hf set 0.0531 -> %.6f\n", back);
        }
        // Pitch: steady 1 kHz sines, a 15 kHz image test and noise at off-unity pitches.
        for (double p : {1.0, 0.5, 0.8, 0.95, 1.05, 1.25, 2.0}) {
            char n[64];
            std::snprintf(n, sizeof n, "sine1k_p%.2f", p);
            run(n, "pitch_sine", p, SINE1K, sg, static_cast<float>(p), -1.f, pl);
        }
        run("sine15k_p1.00", "pitch_hi", 1.0, SINE15K, sg, 1.f, -1.f, pl);
        run("sine15k_p1.25", "pitch_hi", 1.25, SINE15K, sg, 1.25f, -1.f, pl);
        run("noise_p0.80", "pitch_noise", 0.8, NOISE, ng, 0.8f, -1.f, nl);
        if (muted) {
            run("noise_p1.25", "pitch_noise", 1.25, NOISE, ng, 1.25f, -1.f, nl);
            run("noise_p0.50", "pitch_noise", 0.5, NOISE, ng, 0.5f, -1.f, nl);
        }
        // Pass-by: AL_PITCH from the game's Doppler formula, updated every 1/60 s.
        std::vector<double> speeds = muted ? std::vector<double>{50.0, 25.0} : std::vector<double>{50.0};
        for (double speed : speeds) {
            char n[64];
            std::snprintf(n, sizeof n, "passby_%02d", int(speed));
            std::string csv = "k,t_target_s,t_actual_s,cap_frame,z_m,v_radial,pitch\n";
            auto pitch_at = [&](double z, double& vr) {
                const double x = 5.0, vz = -speed;
                double dist = std::sqrt(x * x + z * z);
                vr = (z * vz) / (dist + 0.01);
                double f = vr > -343.0 ? 343.0 / (343.0 + vr) : 0.0;
                return std::clamp(f, 0.5, 2.0);
            };
            const double lead = 0.5, travel = 200.0 / speed, dt = 1.0 / 60;
            double vr = 0;
            float p0 = static_cast<float>(pitch_at(100.0, vr));
            Segment s = play(n, "passby", speed, SINE1K, sg, p0, -1.f, lead + travel + 0.5);
            const double t0 = s.t_play;
            int K = int(std::ceil((travel) / dt));
            for (int k = 0; k <= K; ++k) {
                double tt = lead + k * dt;
                wait_until(t0 + tt);
                double z = 100.0 - speed * (k * dt);
                float p = static_cast<float>(pitch_at(z, vr));
                al.alSourcef(src, AL_PITCH, p);
                double ta = now_s() - t0;
                char line[256];
                std::snprintf(line, sizeof line, "%d,%.6f,%.6f,%llu,%.4f,%.5f,%.7f\n", k, tt, ta,
                              static_cast<unsigned long long>(capture.frames.load()), z, vr, double(p));
                csv += line;
            }
            wait_until(t0 + lead + travel + 0.5);
            s.cap_stop = capture.frames.load();
            al.alSourceStop(src);
            segs.push_back(s);
            FILE* f = nullptr;
            _wfopen_s(&f, (out + L"\\" + std::wstring(n, n + std::strlen(n)) + L".csv").c_str(), L"w");
            if (f) { std::fputs(csv.c_str(), f); std::fclose(f); }
            wait_until(now_s() + gap);
        }
        logf("run al_error: %d\n", al.alGetError());
        Sleep(600);
        al.alSourcei(src, AL_BUFFER, 0);
        al.alSourcei(src, AL_DIRECT_FILTER, 0);
        al.alDeleteSources(1, &src);
        al.alDeleteFilters(1, &filter);
        al.alDeleteBuffers(NBUF, buf);
        capture.finish();
        if (muted_sessions > 0) set_own_mute(false);
        al.alcMakeContextCurrent(nullptr);
        al.alcDestroyContext(ctx);
        al.alcCloseDevice(dev);
        if (!capture.error.empty()) throw std::runtime_error("capture thread: " + capture.error);

        // Outputs: capture WAV (float32 stereo 48 kHz) and the segment schedule.
        std::vector<unsigned char> h;
        const uint32_t bytes = static_cast<uint32_t>(capture.data.size() * 4);
        for (char c : std::string("RIFF")) h.push_back(static_cast<unsigned char>(c));
        put(h, bytes + 36, 4);
        for (char c : std::string("WAVEfmt ")) h.push_back(static_cast<unsigned char>(c));
        put(h, 16, 4); put(h, 3, 2); put(h, 2, 2); put(h, 48000, 4); put(h, 48000 * 8, 4); put(h, 8, 2); put(h, 32, 2);
        for (char c : std::string("data")) h.push_back(static_cast<unsigned char>(c));
        put(h, bytes, 4);
        FILE* w = nullptr;
        _wfopen_s(&w, (out + L"\\capture.wav").c_str(), L"wb");
        if (!w) throw std::runtime_error("capture.wav create failed");
        std::fwrite(h.data(), 1, h.size(), w);
        std::fwrite(capture.data.data(), 4, capture.data.size(), w);
        std::fclose(w);
        FILE* t = nullptr;
        _wfopen_s(&t, (out + L"\\schedule.tsv").c_str(), L"w");
        if (t) {
            std::fputs("name\tkind\tparam\tpitch\tgain_hf\tseconds\tcap_play\tcap_stop\n", t);
            for (auto& s : segs)
                std::fprintf(t, "%s\t%s\t%.4f\t%.6f\t%.6f\t%.3f\t%llu\t%llu\n", s.name.c_str(), s.kind.c_str(), s.param, s.pitch, s.gain_hf,
                             s.seconds, static_cast<unsigned long long>(s.cap_play), static_cast<unsigned long long>(s.cap_stop));
            std::fclose(t);
        }
        logf("done frames=%llu packets=%u discontinuities=%u muted=%d segments=%zu\n",
             static_cast<unsigned long long>(capture.data.size() / 2), capture.packets, capture.discontinuities, muted ? 1 : 0, segs.size());
    } catch (const std::exception& e) {
        if (muted_sessions > 0) set_own_mute(false);
        logf("probe-openal-backend: FAILED %s\n", e.what());
        timeEndPeriod(1);
        return 1;
    }
    timeEndPeriod(1);
    if (g_log) std::fclose(g_log);
    return 0;
}
