// Shared declarations of the b2B matching units (0xA6C000-0xA70000, Neon object tables, string
// keyed trees and small engine helpers), written from the original's behaviour as these
// functions need them.
#pragma once
#define _SECURE_SCL 0
#include "neon.h"
#include <map>
#include <set>
#include <functional>

// A group of named objects owned by the object tables; its destructor is out of line.
struct ObjectGroup {
    ~ObjectGroup();                                 // 0xA7D870
};

// The owner of every loaded object: three owning trees (n06, 0xA6C120) and the named groups.
struct ObjectTables {
    typedef std::map<SmallString*, NeonObject*, std::less<SmallString*>,
                     NeonAllocator<std::pair<SmallString* const, NeonObject*> > > NamedMap;
    typedef std::set<NeonObject*, std::less<NeonObject*>, NeonAllocator<NeonObject*> > ObjectSet;
    typedef std::map<NeonObject*, int, std::less<NeonObject*>,
                     NeonAllocator<std::pair<NeonObject* const, int> > > KeyedMap;
    typedef std::map<SmallString*, ObjectGroup*, std::less<SmallString*>,
                     NeonAllocator<std::pair<SmallString* const, ObjectGroup*> > > GroupMap;
    IAllocator* alloc;               // +0x00
    KeyedMap keyed;                  // +0x04
    ObjectSet owned;                 // +0x1C
    NamedMap named;                  // +0x34
    GroupMap groups;                 // +0x4C
    ~ObjectTables();                 // 0xA6C7D0
    NeonObject* find_group(const char* name);  // 0xA6C3E0 (n618; the shared find returns the value as NeonObject*)
    void clear();                    // 0xA6C120
    void clear_groups();             // 0xA6C020
};

// A message sink with printf-style output.
struct JobLog {
    virtual void v00(); virtual void v04(); virtual void v08();
    virtual void print(const char* format, ...);    // +0x0C
};
// A job a worker thread runs: initialise, then update until it clears `running`, then shut down.
class Job {
public:
    virtual void v00();
    virtual bool init();                            // +0x04, false when the job cannot start
    virtual void update();                          // +0x08
    virtual void shutdown();                        // +0x0C
    virtual void start();                           // +0x10
    virtual void finish();                          // +0x14
    bool running;                                   // +0x04
    char pad05[0x13];
    JobLog* log;                                    // +0x18
    const char* name;                               // +0x1C
    bool run();                                     // 0xA6FEB0
};
typedef int (__stdcall* ThreadEntry)(void* context, Job* job);
int __stdcall run_job_thread(void* context, Job* job);  // 0x40EF50: runs the job, 1 on success
class Worker {
public:
    virtual void v00(); virtual void v04(); virtual void v08(); virtual void v0c(); virtual void v10();
    virtual void launch(ThreadEntry entry, Job* job);   // +0x14
};
struct ConfigNode;
// The job system: worker threads and the jobs mapped onto them, read from a configuration.
struct JobSystem {
    typedef std::map<Worker*, Job*, std::less<Worker*>,
                     NeonAllocator<std::pair<Worker* const, Job*> > > JobMap;
    IAllocator* alloc;               // +0x00
    JobMap jobs;                     // +0x04
    void load_workers(ConfigNode* config);           // 0xA6C4B0
    void load_jobs(ConfigNode* config);              // 0xA6C900
    void start(ConfigNode* config);                  // 0xA6CE40
};

// The name map (find 0xA6D190, insert 0xA6D4C0, copy constructor 0xA6D650) uses b2A.h's NameMap,
// which spells the allocator as HeapAllocator like the rest of that tree (0xA6BE00-0xA6BFA0).

#include <stdlib.h>
// A hook object that registers itself in a global list ordered by `order` (constructor 0x4B2070)
// and unlinks itself when destroyed (vtable 0xD45564).
struct StartupHook {
    StartupHook* next;                              // +0x04
    void* context;                                  // +0x08
    unsigned order;                                 // +0x0C
    static StartupHook* first;                      // 0xF5EBF8
    virtual ~StartupHook();
    virtual int init() { return 0; }                // 0x741080
    virtual int shutdown() { return 0; }            // 0x741080
    static void operator delete(void* p) { free(p); }
};

// The kernel32 calls these units need (no Windows SDK in the toolchain).
typedef unsigned long DWORD;
typedef void* HANDLE;
extern "C" __declspec(dllimport) DWORD __stdcall WaitForSingleObject(HANDLE handle, DWORD milliseconds);
extern "C" __declspec(dllimport) DWORD __stdcall GetLastError();
enum { WAIT_OBJECT_0 = 0, WAIT_ABANDONED = 0x80, WAIT_TIMEOUT = 0x102 };
int __stdcall neon_fail_os(DWORD os_error);         // 0xA672E0: reports an OS error code
// A wrapper of a waitable kernel handle (event, mutex, thread).
class Waitable {
public:
    virtual void v00();
    HANDLE handle;                                  // +0x04
    int wait(unsigned timeout);                     // 0xA6FCF0
};

#include "b2F.h"
void* mem_alloc(size_t size, int align, int flags); // 0x5B4010: engine heap, else _aligned_malloc
void mem_free(void* p);                             // 0x5B4040
bool __stdcall str_copy(char* dst, const char* src, int capacity); // 0xA66940
struct ClassInfo;                                   // a static class descriptor
class ObjectFactory;
// A named engine object (vtable slot 1 tests its class, slot 2 is the deleting destructor).
class EngineObject {
public:
    virtual void v00();
    virtual bool is_a(const ClassInfo* type);       // +0x04
    virtual ~EngineObject();                        // +0x08
    char pad04[0x14];
    ObjectFactory* factory;                         // +0x18
    char pad1c[4];
    const char* name;                               // +0x20
    void set_name(const char* name);                // 0xBA0100
};
class ObjectFactory {
public:
    char pad0[0xB24];
    void* scene_handle;                             // +0xB24
    EngineObject* create(const ClassInfo* type, const char* name, int flags); // 0xBA5070
    void add(EngineObject* object);                 // 0xBA4DB0
    EngineObject* find(const char* name);           // 0xBA5410
};
ObjectFactory* acquire_scene(void* handle, int flags); // 0xB99110: a counted reference, or null
void release_scene(ObjectFactory* scene);           // 0xB991A0
// Holds a counted scene reference for one scope.
class SceneRef {
public:
    explicit SceneRef(ObjectFactory* s) : scene(s) {}
    ~SceneRef() { if (scene) release_scene(scene); }
    void reset() { if (scene) release_scene(scene); scene = 0; }
    ObjectFactory* operator->() const { return scene; }
    ObjectFactory* scene;
};
extern const char* text_camera_name;                // 0xE51CD0: "2dTextCamera"
EngineObject* find_text_camera(EngineObject* owner); // 0xA6D920
// Objects waiting to be replaced: each old object gives its name to its replacement (null to
// drop the name) and is destroyed.
// The replacement list starts with a one-slot polymorphic member whose vtable 0xCE7724 is shared
// (identical-code folding) with the movement schema's ElementType (n36); same declaration as there.
class ElementType {
public:
    virtual void describe();
    ~ElementType() {}
};
struct ObjectReplacement {
    ElementType tag;                                // +0x00
    NeonVector<EngineObject*> old_objects;          // +0x04
    NeonVector<EngineObject*> replacements;         // +0x1C
    ~ObjectReplacement();                           // 0xA6E7F0
    void apply();                                   // 0xA6E740
};

// The animation tracks of a node behind an interface (0xA6F100 and 0xA6F200 use these slots):
// each track has a name (with an optional "[...]" suffix) and a type.
class MemberList {
public:
    virtual void v00();
    virtual unsigned count();                       // +0x04
    virtual void v08();                             // +0x08: the track name (see n620)
    virtual int type(unsigned index);               // +0x0C
    virtual void v10(); virtual void v14(); virtual void v18(); virtual void v1c();
    virtual void v20(); virtual void v24(); virtual void v28(); virtual void v2c();
    virtual void v30(); virtual void v34(); virtual void v38(); virtual void v3c();
    virtual void remove(unsigned index);            // +0x40
};
class GroupNode {
public:
    virtual void v00(); virtual void v04(); virtual void v08(); virtual void v0c();
    virtual void v10(); virtual void v14(); virtual void v18(); virtual void v1c();
    virtual void v20();
    virtual void get_members(MemberList** out);     // +0x24
    virtual void release(MemberList* list);         // +0x28
    virtual void begin_edit(MemberList* list);      // +0x2C
    virtual void end_edit(MemberList* list);        // +0x30
};
struct NodeGroup {
    unsigned count();                               // 0xAC3D60
    GroupNode* node(unsigned index);                // 0xAC3D70
};
void prune_members(NodeGroup* group, const int* keep_types, unsigned keep_count); // 0xA6F100

// Converts an animation packet object into another packet class (0xA6F950).
extern ClassInfo anim_packet_class;                 // 0xF59FB8: the common packet base
extern ClassInfo anim_packet_class_a;               // 0xF59EF8
extern ClassInfo anim_packet_class_b;               // 0xF59E78
extern ClassInfo anim_packet_class_c;               // 0xF59DF8
extern ClassInfo anim_packet_class_d;               // 0xF59D78
void copy_anim_packet(EngineObject* from, EngineObject* to); // 0xA6EB20
EngineObject* convert_anim_packet(EngineObject* source, const ClassInfo* target); // 0xA6F950

void __stdcall release_block(void* block, unsigned size); // 0xA6FCA0
class BlockOwnerBase {                              // vtable 0xCEB340
public:
    virtual ~BlockOwnerBase() {}
};
class BlockOwner : public BlockOwnerBase {          // vtable 0xD316C8
public:
    char pad04[0x2C];
    void* block;                                    // +0x30, 16 bytes
    virtual ~BlockOwner();                          // 0xA6FF30
};
