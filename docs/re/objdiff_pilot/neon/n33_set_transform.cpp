// 0xB12710: sets a rigid body's transform. The matrix is copied in, its w column forced to
// (0, 0, 0, 1), the orientation copy takes it with the origin moved by the rotated
// centre-of-mass offset, the inverse and derived matrices are rebuilt (0xB0F730,
// 0xB100F0), a sleeping body outside any island can wake its island (0xB24E70), the
// previous transform is overwritten and every attached object resynchronises (0xABC7B0).
// Hand-written for the objdiff matching trial (docs/re/OBJDIFF_PILOT.md).
#include <string.h>
#include "neon.h"
#pragma function(memcpy)    // the original calls the CRT memcpy for these copies

union Lanes
{
    __m128 v;
    float f[4];
};

extern const __m128 neon_lane_w;   // 0xCAF430
extern const __m128 neon_all_bits; // 0xCAF460

inline __m128 scalar(float s) { Lanes u; u.f[0] = s; return u.v; }
inline __m128 splat(float s) { __m128 v = scalar(s); return _mm_shuffle_ps(v, v, 0); }

__forceinline __m128 select(__m128 v, __m128 value, __m128 mask)
{
    return _mm_or_ps(_mm_and_ps(value, mask), _mm_and_ps(_mm_xor_ps(mask, neon_all_bits), v));
}

struct Matrix44
{
    __m128 row[4];
    Matrix44& operator=(const Matrix44& o)
    {
        row[0] = o.row[0]; row[1] = o.row[1]; row[2] = o.row[2]; row[3] = o.row[3];
        return *this;
    }
};

__forceinline __m128 to_world(const Matrix44& m, __m128 f)
{
    return _mm_add_ps(_mm_add_ps(_mm_mul_ps(_mm_shuffle_ps(f, f, 0xFF), m.row[3]),
                                 _mm_mul_ps(_mm_shuffle_ps(f, f, 0x55), m.row[1])),
                      _mm_add_ps(_mm_mul_ps(_mm_shuffle_ps(f, f, 0xAA), m.row[2]),
                                 _mm_mul_ps(_mm_shuffle_ps(f, f, 0x00), m.row[0])));
}

class PhysIslandRef {
public:
    void wake_island(int frame);                     // 0xB24E70
};

struct PhysScene {
    char pad0[0x60];
    int frame;                                       // +0x60
};

class Attachment {
public:
    void sync();                                     // 0xABC7B0
    char pad0[0xE0];
    Attachment* next;                                // +0xE0
};

class RigidBody {
public:
    char pad0[0x18];
    PhysIslandRef* island;                           // +0x18
    char pad1c[0x10];
    bool in_island;                                  // +0x2C
    char pad2d[0x13];
    Matrix44 previous;                               // +0x40
    char pad80[0x110];
    Matrix44 orientation;                            // +0x190
    Matrix44 transform;                              // +0x1D0
    char pad210[0x20];
    __m128 centre_offset;                            // +0x230
    char pad240[0xE8];
    Attachment* attachments;                         // +0x328
    PhysScene* scene;                                // +0x32C
    char pad330[0xD0];
    int island_index;                                // +0x400
    void update_inverse();                           // 0xB0F730
    void derive_matrices();                          // 0xB100F0
    void set_transform(const Matrix44* m, bool wake);
};

void RigidBody::set_transform(const Matrix44* m, bool wake)
{
    memcpy(&transform, m, sizeof(Matrix44));
    transform.row[0] = select(transform.row[0], splat(0.0f), neon_lane_w);
    transform.row[1] = select(transform.row[1], splat(0.0f), neon_lane_w);
    transform.row[2] = select(transform.row[2], splat(0.0f), neon_lane_w);
    transform.row[3] = select(transform.row[3], splat(1.0f), neon_lane_w);
    orientation = transform;
    orientation.row[3] = _mm_add_ps(to_world(transform, centre_offset), orientation.row[3]);
    update_inverse();
    derive_matrices();
    if (wake && island_index == -1)
    {
        int frame = scene->frame;
        (in_island ? island : 0)->wake_island(frame);
    }
    memcpy(&previous, &transform, sizeof(Matrix44));
    for (Attachment* a = attachments; a; a = a->next)
        a->sync();
}
