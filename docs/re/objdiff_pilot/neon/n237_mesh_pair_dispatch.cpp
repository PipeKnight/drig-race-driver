// 0x00ADBD50: mesh/mesh collision dispatch entry; builds both support states and runs the pair query.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (70.68%): the original loads the query pointer and both margins before the call (margins in ebx/ebp,
// the query spilled to an argument slot); every source order tried schedules them lazily.

struct SupportState { char pad[0x20]; };
struct ShapeTypeInfo { char pad[0x10]; };
struct CollisionShape {
    char pad0[0x10];
    int type;                                       // +0x10
    char pad14[0x15C];
    int margin;                                     // +0x170
};
extern ShapeTypeInfo g_shape_types[];               // 0xE533D0
void __cdecl init_support(SupportState* out, CollisionShape* shape);  // 0xB41F80
struct PairQuery {
    void run(CollisionShape* a, CollisionShape* b, SupportState* sa, SupportState* sb, int ma, int mb,
             ShapeTypeInfo* ta, ShapeTypeInfo* tb, void* out);                  // 0xB80860
};

void __cdecl mesh_pair_dispatch(CollisionShape* a, CollisionShape* b, void* out, PairQuery** query)
{
    SupportState sa;
    SupportState sb;
    init_support(&sa, a);
    init_support(&sb, b);
    (*query)->run(a, b, &sa, &sb, a->margin, b->margin, &g_shape_types[a->type], &g_shape_types[b->type], out);
}
