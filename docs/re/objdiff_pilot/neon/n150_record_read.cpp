// 0x00A653A0, 0x00A65760, 0x00A65A40: records read field by field from a reference-counted bit
// stream that is passed by value. This translation unit was built with /GS (see units.json
// flags_add): its EH frames carry the security cookie, unlike the rest of the Neon scope.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).

// Intrusive reference count at +0x04, released through the virtual deleting destructor.
struct Shared {
    virtual ~Shared();
    int refs;
};

// Bit stream reader (methods outside the Neon scope). The typed reads are forced inline: each
// expansion's temporary gets its own scope, so the 64-bit and 32-bit temporaries of
// RecordHeader::read share one stack slot as in the original.
struct BitStream : Shared {
    bool expect_type(int type);                  // 0xA342C0
    bool read_bits(void* out, unsigned bits);    // 0xA341B0
    bool read_id(void* out);                     // 0x715310
    bool read_text(char* out, unsigned size);    // 0x714500
    template <class T> __forceinline bool read(T& out, unsigned bits)
    {
        T v;
        if (!read_bits(&v, bits))
            return false;
        out = v;
        return true;
    }
    __forceinline bool read_flag(bool& out)
    {
        char b = 0;
        if (!read_bits(&b, 1))
            return false;
        out = b != 0;
        return true;
    }
};

// Counted handle: holds one reference for its lifetime.
template <class T> struct Ref {
    T* p;
    Ref(const Ref& o) : p(o.p) { if (p) p->refs++; }
    ~Ref() { if (p && --p->refs == 0) delete p; }
    T* operator->() const { return p; }
};

struct RecordHeader {
    char pad00[0x10];
    unsigned __int64 stamp;     // +0x10
    int id[2];                  // +0x18
    unsigned value;             // +0x20
    bool flag;                  // +0x24
    bool read(Ref<BitStream> s);
};

struct RecordEntry : RecordHeader {
    int owner[2];               // +0x28
    char name[0x40];            // +0x30
    int group[2];               // +0x70
    char title[0x80];           // +0x78
    bool read(Ref<BitStream> s);
};

struct RecordInfo {
    int id[2];                  // +0x00
    char name[0x80];            // +0x08
    unsigned char kind;         // +0x88
    unsigned first;             // +0x8C
    unsigned second;            // +0x90
    bool read(Ref<BitStream> s);
};

bool RecordHeader::read(Ref<BitStream> s)
{
    bool ok = s->expect_type(10) && s->read(stamp, 64) && s->read_id(id) && s->expect_type(8)
        && s->read(value, 32) && s->expect_type(1) && s->read_flag(flag);
    return ok;
}

bool RecordEntry::read(Ref<BitStream> s)
{
    bool ok = RecordHeader::read(s) && s->read_id(owner) && s->read_text(name, 0x40)
        && s->read_id(group) && s->read_text(title, 0x80);
    return ok;
}

bool RecordInfo::read(Ref<BitStream> s)
{
    bool ok = s->read_id(id) && s->read_text(name, 0x80) && s->expect_type(3)
        && s->read_bits(&kind, 8) && s->expect_type(8) && s->read(first, 32) && s->expect_type(8)
        && s->read(second, 32);
    return ok;
}
