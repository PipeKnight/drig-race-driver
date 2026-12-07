// 0x00B466A0: the support point of a Y-axis cylinder in a direction:
// the rim point (radius along the horizontal part of the direction, the
// half height signed by the direction's y), then the shared margin step
// (0xB41BC0). A direction with no horizontal part picks the axis point.
// Hand-written for the objdiff matching trial (docs/re/OBJDIFF_PILOT.md).
#include <math.h>
#include "neon.h"

union Lanes
{
    __m128 v;
    float f[4];
};

extern const __m128 neon_lane_x;   // 0xCAF400
extern const __m128 neon_lane_y;   // 0xCAF410
extern const __m128 neon_lane_z;   // 0xCAF420
extern const __m128 neon_lane_w;   // 0xCAF430
extern const __m128 neon_all_bits; // 0xCAF460
extern const float RAY_TOLERANCE;  // 0xCB22E4

inline float lane0(__m128 v) { Lanes u; u.v = v; return u.f[0]; }

// Replaces the lanes selected by mask with value.
__forceinline __m128 select(__m128 v, __m128 value, __m128 mask)
{
    return _mm_or_ps(_mm_and_ps(value, mask), _mm_and_ps(_mm_xor_ps(mask, neon_all_bits), v));
}

inline __m128 scalar(float s) { Lanes u; u.f[0] = s; return u.v; }
inline __m128 splat(float s) { __m128 v = scalar(s); return _mm_shuffle_ps(v, v, 0); }

struct SupportCylinder
{
    char pad000[0x220];
    float margin;      // +0x220
    char pad224[0x1C];
    float radius;      // +0x240
    float half_height; // +0x244
};

void add_margin(__m128* out, const __m128* direction, float margin); // 0xB41BC0

void cylinder_support(const SupportCylinder* c, __m128* out, const __m128* direction)
{
    __m128 d = *direction;
    __m128 halves = rotate_halves_ps(d);
    float horizontal = sqrtf(lane0(_mm_add_ps(_mm_mul_ps(rotate_halves_ps(d), halves), _mm_mul_ps(d, d))));
    Lanes zero;
    zero.f[3] = 0.0f; zero.f[2] = 0.0f; zero.f[1] = 0.0f; zero.f[0] = 0.0f;
    __m128 p;
    if (horizontal > RAY_TOLERANCE)
    {
        float s = c->radius / horizontal;
        p = select(zero.v, scalar(lane0(d) * s), neon_lane_x);
        float h;
        if (lane0(rotate_lanes_ps(d)) < 0.0f)
            h = -c->half_height;
        else
            h = c->half_height;
        p = select(p, splat(h), neon_lane_y);
        p = select(p, splat(lane0(rotate_halves_ps(d)) * s), neon_lane_z);
        p = select(p, splat(1.0f), neon_lane_w);
    }
    else
    {
        p = select(zero.v, scalar(0.0f), neon_lane_x);
        float h;
        if (lane0(rotate_lanes_ps(d)) < 0.0f)
            h = -c->half_height;
        else
            h = c->half_height;
        p = select(p, splat(h), neon_lane_y);
        p = select(p, splat(0.0f), neon_lane_z);
        p = select(p, splat(1.0f), neon_lane_w);
    }
    *out = p;
    add_margin(out, direction, c->margin);
}
