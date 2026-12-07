// 0x00B100F0: derive the two rotated matrices of a physical pose.
// Hand-written for the objdiff matching trial (docs/re/OBJDIFF_PILOT.md).
#include "neon.h"

extern const float pose_unit_w; // 0xCAF888, 1.0

struct Matrix44 { __m128 row[4]; };

#define SPLAT(v, i) _mm_shuffle_ps((v), (v), (i) * 0x55)

// One row of a * b: the row's lanes weight the rows of b.
__forceinline __m128 transform_row(__m128 v, const Matrix44& b)
{
    __m128 x = _mm_mul_ps(SPLAT(v, 0), b.row[0]);
    __m128 y = _mm_mul_ps(SPLAT(v, 1), b.row[1]);
    __m128 z = _mm_mul_ps(SPLAT(v, 2), b.row[2]);
    __m128 w = _mm_mul_ps(SPLAT(v, 3), b.row[3]);
    return _mm_add_ps(_mm_add_ps(x, y), _mm_add_ps(z, w));
}

__forceinline void transpose(Matrix44& out, const Matrix44& m)
{
    __m128 lo02 = _mm_unpacklo_ps(m.row[0], m.row[2]);
    __m128 lo13 = _mm_unpacklo_ps(m.row[1], m.row[3]);
    __m128 hi02 = _mm_unpackhi_ps(m.row[0], m.row[2]);
    __m128 hi13 = _mm_unpackhi_ps(m.row[1], m.row[3]);
    out.row[0] = _mm_unpacklo_ps(lo02, lo13);
    out.row[1] = _mm_unpackhi_ps(lo02, lo13);
    out.row[2] = _mm_unpacklo_ps(hi02, hi13);
    out.row[3] = _mm_unpackhi_ps(hi02, hi13);
}

__forceinline void multiply(Matrix44& out, const Matrix44& a, const Matrix44& b)
{
    out.row[0] = transform_row(a.row[0], b);
    out.row[1] = transform_row(a.row[1], b);
    out.row[2] = transform_row(a.row[2], b);
    out.row[3] = transform_row(a.row[3], b);
}

struct RigidBody
{
    char pad00[0x90];
    Matrix44 local_a;    // +0x90
    Matrix44 rotated_a;  // +0xD0
    Matrix44 rotated_b;  // +0x110
    Matrix44 local_b;    // +0x150
    Matrix44 orientation; // +0x190
    void derive_matrices();
};

void RigidBody::derive_matrices()
{
    Matrix44 r = orientation;
    __declspec(align(16)) float unit[4] = { 0.0f, 0.0f, 0.0f, pose_unit_w };
    r.row[3] = *(const __m128*)unit;
    Matrix44 rt;
    transpose(rt, r);
    Matrix44 t;
    multiply(t, local_a, r);
    multiply(rotated_a, rt, t);
    multiply(t, local_b, r);
    multiply(rotated_b, rt, t);
}
