// 0xB12F80: per-step external forces of a rigid body (docs/IMPACT_FRAME.md item 2):
// mass * gravity_scale * gravity, then quadratic drag on each body-local axis with a
// coefficient chosen by the sign of the local velocity. Each drag force is limited so it
// cannot reverse the velocity within one step (|v| / (limit * dt)), and the result is
// rotated back into world space before it is added (0xB0FB10).
// Hand-written for the objdiff matching trial (docs/re/OBJDIFF_PILOT.md).
#include <math.h>
#include "neon.h"

union Lanes
{
    __m128 v;
    float f[4];
};

inline float lane0(__m128 v) { Lanes u; u.v = v; return u.f[0]; }
inline __m128 scalar(float s) { Lanes u; u.f[0] = s; return u.v; }
inline __m128 splat(float s) { __m128 v = scalar(s); return _mm_shuffle_ps(v, v, 0); }

struct Vec4
{
    __m128 v;
    Vec4() {}
    Vec4(const Vec4& o) : v(o.v) {}
    Vec4& operator=(const Vec4& o) { v = o.v; return *this; }
};
struct Frame { __m128 row[4]; };

Vec4 local(const Vec4& v, const Frame& m); // 0x770AB0

__forceinline __m128 rot1(const __m128& v)
{
    __m128i lo = _mm_srli_si128((const __m128i&)v, 4);
    __m128i hi = _mm_slli_si128((const __m128i&)v, 12);
    return _mm_or_ps((__m128&)hi, (__m128&)lo);
}
__forceinline __m128 rot2(const __m128& v)
{
    __m128i lo = _mm_srli_si128((const __m128i&)v, 8);
    __m128i hi = _mm_slli_si128((const __m128i&)v, 8);
    return _mm_or_ps((__m128&)hi, (__m128&)lo);
}

__forceinline __m128 to_world(const Frame& m, __m128 f)
{
    return _mm_add_ps(_mm_add_ps(_mm_mul_ps(_mm_shuffle_ps(f, f, 0xFF), m.row[3]),
                                 _mm_mul_ps(_mm_shuffle_ps(f, f, 0x55), m.row[1])),
                      _mm_add_ps(_mm_mul_ps(_mm_shuffle_ps(f, f, 0xAA), m.row[2]),
                                 _mm_mul_ps(_mm_shuffle_ps(f, f, 0x00), m.row[0])));
}

static inline void axis_drag(float& f, float v, float coefficient, float limit, float dt)
{
    if (coefficient > 0.0f) {
        float cap = limit * dt;
        f = v * v * coefficient;
        if (cap * f > fabsf(v))
            f = fabsf(v) / cap;
        if (v >= 0.0f)
            f = -f;
    }
}

class RigidBody {
public:
    char pad0[0x190];
    Frame frame;                                     // +0x190
    char pad1d0[0x50];
    Vec4 velocity;                                   // +0x220
    char pad230[0x1A8];
    float drag_pos[3];                               // +0x3D8
    float drag_neg[3];                               // +0x3E4
    float mass;                                      // +0x3F0
    float drag_limit;                                // +0x3F4
    float gravity_scale;                             // +0x3F8
    void add_force(const Vec4* force);               // 0xB0FB10
    void apply_gravity_and_drag(float dt, const Vec4& gravity);
};

void RigidBody::apply_gravity_and_drag(float dt, const Vec4& gravity)
{
    Vec4 force;
    if (gravity_scale != 0.0f) {
        force.v = _mm_mul_ps(splat(mass * gravity_scale), gravity.v);
        add_force(&force);
    }
    float c = drag_pos[0];
    if (c > 0.0f || drag_pos[1] > 0.0f || drag_pos[2] > 0.0f ||
        drag_neg[0] > 0.0f || drag_neg[1] > 0.0f || drag_neg[2] > 0.0f) {
        __m128 v = local(velocity, frame).v;
        float x = lane0(v);
        float y = lane0(rot1(v));
        float z = lane0(rot2(v));
        float fx = 0.0f;
        float fy = 0.0f;
        float fz = 0.0f;
        axis_drag(fx, x, x >= 0.0f ? c : drag_neg[0], drag_limit, dt);
        axis_drag(fy, y, y >= 0.0f ? drag_pos[1] : drag_neg[1], drag_limit, dt);
        axis_drag(fz, z, z >= 0.0f ? drag_pos[2] : drag_neg[2], drag_limit, dt);
        Lanes f;
        f.f[0] = fx;
        f.f[1] = fy;
        f.f[2] = fz;
        f.f[3] = 0.0f;
        force.v = to_world(frame, f.v);
        add_force(&force);
    }
}
