/* Plays the engine voices of grid-engine-backend's commands through the original's own OpenAL library
   (OpenAL32.dll and wrap_oal.dll beside this program), device "Generic Software".
   i686-w64-mingw32-gcc -O2 -o play.exe play_engine_commands.c -lwinmm ; wine play.exe commands.txt
   Lines: B layer rate file | T ms | S slot layer sample | V slot pitch gain (docs/AUDIO_RESEARCH.md §61). */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#define FN(ret, name, args) typedef ret(__cdecl *P##name) args; static P##name name
FN(void *, alcOpenDevice, (const char *)); FN(void *, alcCreateContext, (void *, const int *)); FN(char, alcMakeContextCurrent, (void *));
FN(void, alcGetIntegerv, (void *, int, int, int *)); FN(const char *, alcGetString, (void *, int));
FN(void, alGenSources, (int, unsigned *)); FN(void, alGenBuffers, (int, unsigned *)); FN(void, alBufferData, (unsigned, int, const void *, int, int));
FN(void, alSourcei, (unsigned, int, int)); FN(void, alSourcef, (unsigned, int, float)); FN(void, alSource3f, (unsigned, int, float, float, float));
FN(void, alSourcePlay, (unsigned)); FN(void, alSourceStop, (unsigned)); FN(int, alGetError, (void)); FN(void, alDistanceModel, (int));
int main(int argc, char **argv) {
    HMODULE m = LoadLibraryA("OpenAL32.dll");
    if (!m || argc < 2) return printf("no library or commands\n"), 1;
#define L(name) if (!(name = (P##name)GetProcAddress(m, #name))) return printf("no " #name "\n"), 1
    L(alcOpenDevice); L(alcCreateContext); L(alcMakeContextCurrent); L(alcGetIntegerv); L(alcGetString); L(alGenSources); L(alGenBuffers);
    L(alBufferData); L(alSourcei); L(alSourcef); L(alSource3f); L(alSourcePlay); L(alSourceStop); L(alGetError); L(alDistanceModel);
    void *d = alcOpenDevice("Generic Software");
    if (!d) return printf("no Generic Software device; default %s\n", alcGetString(0, 0x1004)), 1;
    void *c = alcCreateContext(d, 0); alcMakeContextCurrent(c);
    int rate = 0, refresh = 0; alcGetIntegerv(d, 0x1007, 1, &rate); alcGetIntegerv(d, 0x1008, 1, &refresh);
    printf("device %s rate %d refresh %d\n", alcGetString(d, 0x1005), rate, refresh);
    unsigned s[12], b[8]; alGenSources(12, s); alGenBuffers(8, b); alDistanceModel(0);
    for (int i = 0; i < 12; i++) { alSourcei(s[i], 0x202, 1); alSource3f(s[i], 0x1004, 0, 0, -1); }
    FILE *f = fopen(argv[1], "r"); char line[256], name[200]; int i, l; unsigned at; float p, g; double late = 0;
    LARGE_INTEGER q, t0, now; QueryPerformanceFrequency(&q); timeBeginPeriod(1);
    if (!f) return printf("no commands\n"), 1;
    SetPriorityClass(GetCurrentProcess(), HIGH_PRIORITY_CLASS); QueryPerformanceCounter(&t0); int started = 0;
    while (fgets(line, sizeof line, f)) {
        if (sscanf(line, "B %d %u %199s", &l, &at, name) == 3) {
            FILE *w = fopen(name, "rb"); if (!w) return printf("no %s\n", name), 1;
            fseek(w, 0, 2); long n = ftell(w); rewind(w); char *x = malloc(n); fread(x, 1, n, w); fclose(w);
            alBufferData(b[l], 0x1101, x, n, at); free(x);
        } else if (sscanf(line, "T %u", &at) == 1) {
            if (!started) { Sleep(500); QueryPerformanceCounter(&t0); started = 1; }
            for (;;) { QueryPerformanceCounter(&now); double ms = (now.QuadPart - t0.QuadPart) * 1000. / q.QuadPart; if (ms >= at) { if (ms - at > late) late = ms - at; break; } Sleep(1); }
        } else if (sscanf(line, "S %d %d %u", &i, &l, &at) == 3) {
            alSourceStop(s[i]); alSourcei(s[i], 0x1009, b[l]); alSourcei(s[i], 0x1025, at); alSourcePlay(s[i]);
        } else if (sscanf(line, "V %d %f %f", &i, &p, &g) == 3) {
            alSourcef(s[i], 0x1003, p); alSourcef(s[i], 0x100A, g);
        }
    }
    Sleep(300); printf("done, latest command %.1f ms late, error %x\n", late, alGetError()); return 0;
}
