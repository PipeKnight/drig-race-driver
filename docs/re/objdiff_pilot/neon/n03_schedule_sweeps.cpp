// 0xB15B70: queue the contact pairs of every fast-moving body for a continuous sweep and run the
// solvers (docs/ROBUSTNESS_RESEARCH.md; Rust: crates/grid-world/src/continuous.rs).
#include "neon.h"

void PhysWorld::schedule_sweeps(PhysBody* moved)
{
    for (unsigned i = 0; i < solver_count; i++) {
        solvers[i]->queue = 0;
        solvers[i]->reset();
    }
    queued = 0;
    unsigned slot = 0;
    for (PhysBody* body = moved; body; body = body->next) {
        __m128 d = _mm_sub_ps(body->position, *body->previous);
        __m128 len2 = dot4(d, d);
        PhysShape* fast = body->shapes;
        for (; fast; fast = fast->next) {
            float r = fast->radius() * sweep_radius_factor;
            if (r * r < len2.m128_f32[0])
                break;
        }
        if (!fast)
            continue;
        for (PhysShape* s = body->shapes; s; s = s->next) {
            for (ContactPair* p = s->pairs_a; p; p = p->next_a) {
                PhysBody* other;
                if (!s->disabled && !p->shape_a->disabled
                    && ((other = p->shape_a->body) != 0 || body->sweep_fixed)
                    && other != body && p->queued >= 0) {
                    p->queued = -1;
                    p->next_solver = solvers[slot]->queue;
                    solvers[slot]->queue = p;
                    if (parallel && solver_count > 1)
                        slot = (slot + 1) % solver_count;
                    p->next_queued = queued;
                    queued_count++;
                    queued = p;
                }
            }
            for (ContactPair* p = s->pairs_b; p; p = p->next_b) {
                PhysBody* other;
                if (!s->disabled && !p->shape_b->disabled
                    && ((other = p->shape_b->body) != 0 || body->sweep_fixed)
                    && other != body && p->queued >= 0) {
                    p->queued = -1;
                    p->next_solver = solvers[slot]->queue;
                    solvers[slot]->queue = p;
                    if (parallel && solver_count > 1)
                        slot = (slot + 1) % solver_count;
                    p->next_queued = queued;
                    queued_count++;
                    queued = p;
                }
            }
        }
    }
    if (parallel)
        sweep_parallel(1);
    else
        solvers[0]->continuous(this);
}
