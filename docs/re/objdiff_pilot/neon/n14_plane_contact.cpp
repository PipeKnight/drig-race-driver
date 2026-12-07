// 0x00B3C4A0: test a point against a collision plane, optionally carried by a body frame.
// Hand-written for the objdiff matching trial (docs/re/OBJDIFF_PILOT.md).
#include "neon.h"

union Float4
{
    __m128 v;
    struct { float x, y, z, w; };
};

struct PlaneFrame { __m128 row[4]; };

struct CollisionPlane
{
    char pad000[0x170];
    PlaneFrame* frame;   // +0x170 body frame, or null for a world-fixed plane
    int pad174[3];
    __m128* origin;      // +0x180 frame origin
    char pad184[0xBC];
    __m128 normal;       // +0x240 plane normal and offset
};

bool plane_contact(CollisionPlane* plane, const __m128* point, __m128* normal_a, __m128* normal_b, float* depth)
{
    __m128 normal;
    __m128 origin;
    if (plane->frame)
    {
        const PlaneFrame& m = *plane->frame;
        __m128 n = plane->normal;
        normal = _mm_add_ps(_mm_add_ps(_mm_mul_ps(_mm_shuffle_ps(n, n, 0xFF), m.row[3]),
                                       _mm_mul_ps(_mm_shuffle_ps(n, n, 0x55), m.row[1])),
                            _mm_add_ps(_mm_mul_ps(_mm_shuffle_ps(n, n, 0xAA), m.row[2]),
                                       _mm_mul_ps(_mm_shuffle_ps(n, n, 0x00), m.row[0])));
        origin = *plane->origin;
    }
    else
    {
        normal = plane->normal;
        Float4 unit;
        unit.w = 1.0f; unit.z = 0.0f; unit.y = 0.0f; unit.x = 0.0f;
        origin = unit.v;
    }
    Float4 distance;
    distance.v = dot4(normal, _mm_sub_ps(*point, origin));
    if (distance.x < 0.0f)
    {
        *normal_a = normal;
        *normal_b = normal;
        *depth = -distance.x;
        return true;
    }
    return false;
}
