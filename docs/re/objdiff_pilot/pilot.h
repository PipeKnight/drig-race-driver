// Shared declarations of the DRIG objdiff pilot candidates: the layouts and signatures of twenty
// original grid.exe functions, written from the verified behaviour.
//
// Field offsets follow docs/ and the Rust ports; padding stands for fields the pilot does not
// need. Comments give the original address of each function.
#pragma once
#include <stddef.h>
#include <string.h>

struct CareerReputation {            // 0x62C4A0
    int pad0, pad4;
    int rep[5];                      // +0x08..+0x18
    int total_reputation() const;
};

struct VehicleContacts {             // 0x990FC0
    char pad[0xC0];
    int contacts;                    // +0xC0
};
bool wheels_in_contact(const VehicleContacts* v);

extern const char* const g_career_region_keys[5];   // 0xDB4C4C
extern const char* const g_career_rank_keys[4];     // 0xDB4C60
const char* career_region_key(unsigned index);
const char* career_rank_key(unsigned index);

extern float g_additional_ground_clearance;          // 0xE85FC8
void set_additional_ground_clearance(float value);

float __stdcall drift_mph(float metres_per_second); // 0xA7DE00

struct Typed { virtual ~Typed(); virtual int type() const = 0; };
bool is_type_11(Typed* object);                      // 0x958310

struct FlashbackAward {              // 0x6A22A0
    int pad[4];
    int total;                       // +0x10
    int used;                        // +0x14
    int full;                        // +0x18
    int award() const;
};

struct AssistsCar {                  // 0x98E190
    char pad0[0x196C];
    int gear_request;                // +0x196C
    char pad1[0x21F2 - 0x1970];
    bool locked;                     // +0x21F2
};
void set_gear_request(AssistsCar* car, int gear);

struct SponsorSlot { bool primary; int index; };     // 0x4CB690
void __stdcall sponsor_slot_from_index(SponsorSlot* out, unsigned index);

struct AiTargets {                   // 0x996240
    char pad[0xE18];
    float value[8];                  // +0xE18
    void set_target(int index, float value);
};

struct VehicleSpeed { char pad[0xC0]; float speed; };
struct TougeContact {                // 0x631210
    char pad[0x38];
    double first_contact;            // +0x38
    bool touched;                    // +0x40
    bool cleared;                    // +0x41
    char pad2[6];
    VehicleSpeed* vehicle;           // +0x48
    void contact();
};

struct Mt {                          // 0xA68440 / 0xA682A0 / 0xA683B0 / 0xA683E0
    int pad0, pad4;
    unsigned state[624];             // +0x08
    int index;                       // +0x9C8
    explicit Mt(unsigned seed);
    unsigned next();
    float uniform(float lo, float hi);
    unsigned range(unsigned lo, unsigned hi);
};

struct CareerGarages {               // 0x4DA640
    bool has_second_garage_licence() const;
    bool has_third_garage_licences() const;
    int garages() const;
};

struct DoubleVector { int alloc; double* first; double* last; double* end; };
struct DbColumn {                    // 0x826700
    DoubleVector values;
    double value_or_zero(unsigned index) const;
};

struct ResetAction { virtual ~ResetAction(); };
struct FinalBoundaryReset : ResetAction {   // 0x7E1110, vtable 0xCE438C
    int car;
    bool reverse;
    FinalBoundaryReset(int car, bool reverse);
    ~FinalBoundaryReset();
};

const char* __stdcall find_substring(const char* text, const char* pattern); // 0xA66880

// grid-world contact slot (0x80 bytes): base ctor 0xB82880, vtable 0xD3D434
struct __declspec(align(16)) Vec4 { float x, y, z, w; };
struct ContactBase {
    ContactBase();
    ~ContactBase();
    void set_active(int on);
    virtual void touch();
    char pad[0x0B];
    bool flag0f;
    char pad2[0x24 - 0x10];
};
struct Contact : ContactBase {
    bool enabled;                    // +0x24
    int a28, a2c, a30, a34;          // +0x28..+0x34
    float f38, f3c;                  // +0x38, +0x3C
    char pad3[0x50 - 0x40];
    Vec4 v50, v60;                   // +0x50, +0x60
    bool b70;                        // +0x70
    Contact();
    void touch();
};
struct ContactAllocator { virtual void a0(); virtual void a1(); virtual void* alloc(size_t size, size_t align); };
struct ContactHeap { ContactAllocator* impl; };
Contact* alloc_contacts(unsigned count, ContactHeap& heap);
