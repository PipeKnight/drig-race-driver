// 0x00AE0CF0: the segment origin + t * delta against a finite Y-axis cylinder
// (half height h, radius r) in the frame of a shape: both caps first (codes
// 2 and -2), then the side wall through the quadratic in x and z (code 1).
// Each accepted parameter goes to the shared interval collector (0xADBAC0).
// Hand-written for the objdiff matching trial (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (66%): VC8 SP1 here shares the byte shifts of repeated lane rotations
// of the same vector; the original recomputes every rotation in full.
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

extern const float RAY_TOLERANCE; // 0xCB22E4

struct Vec4
{
    __m128 v;
    Vec4() {}
    Vec4(const Vec4& o) : v(o.v) {}
    Vec4& operator=(const Vec4& o) { v = o.v; return *this; }
};
struct Frame { __m128 row[4]; };

Vec4 local(const Vec4& v, const Frame& m); // 0x770AB0
void round_contacts_add(float t, int code, float* t_in, float* t_out, int* code_in, int* code_out, bool* hit); // 0xADBAC0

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

static inline __m128 point_at(__m128 p, __m128 d, float t)
{
    return _mm_add_ps(_mm_mul_ps(splat(t), d), p);
}

bool cylinder_cut(const Vec4* origin, const Vec4* delta, const Vec4* centre, const Frame* frame,
                  float h, float r, float* t_in, float* t_out, int* code_in, int* code_out)
{
    float r2 = r * r;
    Vec4 rel;
    rel.v = _mm_sub_ps(origin->v, centre->v);
    Vec4 lp = local(rel, *frame);
    Vec4 ld = local(*delta, *frame);
    __m128 p = lp.v;
    __m128 d = ld.v;
    *t_in = 0.0f;
    *t_out = 0.0f;
    *code_in = -999;
    *code_out = -999;
    bool hit = false;

    if (fabsf(lane0(rot1(d))) > RAY_TOLERANCE)
    {
        float t_top = (h - lane0(rot1(p))) / lane0(rot1(d));
        float t_bottom = (-h - lane0(rot1(p))) / lane0(rot1(d));
        if (t_top < 0.0f && t_bottom < 0.0f)
            return false;
        __m128 q = point_at(p, d, t_top);
        if (lane0(_mm_add_ps(_mm_mul_ps(rot2(q), rot2(q)), _mm_mul_ps(q, q))) <= r2)
            round_contacts_add(t_top, 2, t_in, t_out, code_in, code_out, &hit);
        q = point_at(p, d, t_bottom);
        if (lane0(_mm_add_ps(_mm_mul_ps(q, q), _mm_mul_ps(rot2(q), rot2(q)))) <= r2)
            round_contacts_add(t_bottom, -2, t_in, t_out, code_in, code_out, &hit);
    }

    if (fabsf(lane0(rot2(d))) + fabsf(lane0(d)) > RAY_TOLERANCE)
    {
        float a = lane0(_mm_add_ps(_mm_mul_ps(d, d), _mm_mul_ps(rot2(d), rot2(d))));
        if (fabsf(a) > RAY_TOLERANCE)
        {
            float b = lane0(_mm_add_ps(_mm_mul_ps(rot2(p), rot2(d)), _mm_mul_ps(d, p))) * 2.0f;
            float c = lane0(_mm_add_ps(_mm_mul_ps(p, p), _mm_mul_ps(rot2(p), rot2(p))));
            float disc = b * b - (c - r2) * a * 4.0f;
            if (disc < 0.0f)
                return false;
            float s = sqrtf(disc);
            float t[2];
            t[0] = (s - b) / (a * 2.0f);
            t[1] = (-b - s) / (a * 2.0f);
            for (unsigned i = 0; i < 2; ++i)
            {
                float ti = t[i];
                __m128 q = point_at(p, d, ti);
                if (lane0(rot1(q)) >= -h && lane0(rot1(q)) <= h)
                    round_contacts_add(ti, 1, t_in, t_out, code_in, code_out, &hit);
            }
        }
    }
    return hit;
}
