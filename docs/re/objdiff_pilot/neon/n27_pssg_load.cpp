// 0xABACA0: loads a PSSG file into the next database slot. A first load by name (flag 0)
// that answers 19 ("not found") falls back to a fallback search (0xABA7E0) and then to a
// load from "<base dir><separator><file name>" with flag 1, optionally inside a shader
// context. Success records the database's first word in a slot list; other results report
// "PSSG result was %d" unless the stream says 60 (cancelled).
// Fuzzy (86%): the original moves the "not 19" name copy out of line and merges the early
// return into the shared epilogue; no source order tried reproduces both (block layout).
#include "neon.h"

int pssg_load(void* database, const char* path, int reserved, int search);   // 0xB99DB0
void __stdcall str_copy(char* dst, const char* src, int capacity);                      // 0xA66940
void __stdcall str_append(char* dst, const char* src, int capacity);                    // 0xA668D0
extern const char path_separator[];                                           // 0xCF4780

struct ShaderContext;
ShaderContext* shader_context_open(void* source, int flags);                  // 0xB99140
void shader_context_release(ShaderContext* context);                          // 0xB96320
extern ShaderContext* g_current_shader_context;                               // 0xF60EB0
extern int g_pssg_pending_a;                                                  // 0xF60A04
extern int g_pssg_pending_b;                                                  // 0xF5ED08
extern bool g_pssg_pending_flag;                                              // 0xF5ED0C

struct NameString {
    int length;
    const char* text;                                // +0x04
    void assign(const NameString& other);            // 0x5E17E0
};

struct StreamState {
    virtual void m00();
    virtual void m04();
    virtual int status();                            // +0x08
};
struct StreamOwner {
    char pad0[0x14];
    StreamState state;                               // +0x14
};

struct PathString {
    int capacity;
    char* text;
    char storage[0x104];
    PathString(const char* base) : capacity(0x104), text(storage) { str_copy(text, base, 0x104); }
    void append(const char* s) { str_append(text, s, capacity); }
};

struct ContextScope {
    ShaderContext* context;
    void* source;
    ContextScope(void* s) { source = s; context = shader_context_open(s, 0); }
    ~ContextScope() { if (context) shader_context_release(context); }
    void release() { if (context) { shader_context_release(context); context = 0; } }
};

class PssgLoader {
public:
    char pad0[0x0C];
    const char* base_dir;                            // +0x0C
    char pad10[0x108];
    StreamOwner* stream;                             // +0x118
    NameString name;                                 // +0x11C
    char pad124[0x104];
    NameString file_name;                            // +0x228
    char pad230[0x108];
    int reset_pending;                               // +0x338
    char pad33c[4];
    void* shader_source;                             // +0x340
    char pad344[8];
    int* database;                                   // +0x34C
    char pad350[4];
    int loaded[0x100];                               // +0x354
    int loaded_count;                                // +0x754
    int load_fallback();                             // 0xABA7E0
    int load();
};

int PssgLoader::load()
{
    int result;
    int status = pssg_load(database, name.text, 0, 0);
    if (status != 19) {
        file_name.assign(name);
        result = 0;
    } else {
        result = load_fallback();
        if (result != 0)
            return result;
    }
    PathString path(base_dir);
    path.append(path_separator);
    path.append(file_name.text);
    if (status == 19) {
        if (reset_pending) {
            g_pssg_pending_a = 0;
            g_pssg_pending_b = 0;
        }
        if (shader_source != 0) {
            ContextScope scope(shader_source);
            ShaderContext* context = scope.context;
            scope.release();
            g_current_shader_context = context;
            status = pssg_load(database, path.text, 0, 1);
            g_current_shader_context = 0;
        } else {
            status = pssg_load(database, path.text, 0, 1);
        }
        g_pssg_pending_a = 0;
        g_pssg_pending_b = 0;
        g_pssg_pending_flag = false;
    }
    if (status == 0) {
        loaded[loaded_count++] = *database;
        return result;
    }
    if (stream->state.status() != 60)
        return neon_fail(0x55);
    return neon_error(5, "Failed to load \"%s\", PSSG result was %d", name.text, status);
}
