// 0x00B41910: the support distances of a box along a list of directions.
// Hand-written for the objdiff matching trial (docs/re/OBJDIFF_PILOT.md).
#include "neon.h"

// A scalar kept in every lane of a vector register.
union Lanes
{
    __m128 v;
    float f[4];
};

struct SimdScalar
{
    __m128 v;
    SimdScalar(__m128 x) : v(x) {}
    operator float() const { Lanes u; u.v = v; return u.f[0]; }
};

inline __m128 splat(float s)
{
    Lanes u;
    u.f[0] = s;
    return _mm_shuffle_ps(u.v, u.v, 0);
}

extern const __m128 neon_sign_bits; // 0xCAF470, the sign bit of every lane

__forceinline __m128 sign_mask()
{
    static const __m128 mask = neon_sign_bits;
    return mask;
}

inline SimdScalar operator-(const SimdScalar& s) { return SimdScalar(_mm_xor_ps(s.v, sign_mask())); }

struct SimdVector
{
    __m128 v;
    SimdVector() {}
    SimdVector(__m128 x) : v(x) {}
    SimdVector(float x, float y, float z, float w)
    {
        Lanes u;
        u.f[0] = x; u.f[1] = y; u.f[2] = z; u.f[3] = w;
        v = u.v;
    }
    SimdScalar x() const { return SimdScalar(v); }
    SimdScalar y() const { return SimdScalar(rotate_lanes_ps(v)); }
    SimdScalar z() const { return SimdScalar(rotate_halves_ps(v)); }
};

inline SimdVector operator*(float s, const SimdVector& a) { return SimdVector(_mm_mul_ps(splat(s), a.v)); }
inline SimdScalar dot(const SimdVector& a, const SimdVector& b) { return SimdScalar(dot4_ps(a.v, b.v)); }

struct SupportBox
{
    char pad000[0x240];
    SimdVector half_extent; // +0x240
};

void box_support(float* out, const SimdVector* directions, unsigned count, int, const SupportBox* box)
{
    for (unsigned i = 0; i < count; ++i)
    {
        SimdVector d = -1.0f * directions[i];
        float x;
        if (d.x() < 0.0f)
            x = -box->half_extent.x();
        else
            x = box->half_extent.x();
        float y;
        if (d.y() < 0.0f)
            y = -box->half_extent.y();
        else
            y = box->half_extent.y();
        float z;
        if (d.z() < 0.0f)
            z = -box->half_extent.z();
        else
            z = box->half_extent.z();
        out[i] = -dot(SimdVector(x, y, z, 1.0f), d);
    }
}
