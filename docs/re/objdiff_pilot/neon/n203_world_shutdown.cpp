// 0x00AD8240: releases the world's worker tasks, buffers, bodies, joints and subsystems.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1B.h"

void SimWorld::shutdown()
{
    unsigned i;
    if (island_buffer) {
        allocator->free(island_buffer);
        island_buffer = 0;
    }
    if (workers) {
        for (i = 0; i < worker_count; ++i) {
            if (workers[i])
                destroy(workers[i]);
        }
        allocator->free(workers);
        workers = 0;
    }
    if (tasks_a) {
        for (i = 0; i < worker_count; ++i) {
            events_a.remove(&tasks_a[i].event);
            tasks_a[i].~WorkerTask();
        }
        allocator->free(tasks_a);
        tasks_a = 0;
    }
    if (scratch) {
        for (i = 0; i < scratch_count; ++i) {
            if (scratch[i]) {
                void* p = scratch[i];
                if (p)
                    allocator->free(p);
            }
        }
        allocator->free(scratch);
        scratch = 0;
    }
    if (tasks_b) {
        for (i = 0; i < scratch_count; ++i) {
            events_b.remove(&tasks_b[i].event);
            tasks_b[i].~WorkerTask();
        }
        allocator->free(tasks_b);
        tasks_b = 0;
    }
    for (SimListener* l = listeners; l; ) {
        SimListener* next = l->next;
        l->~SimListener();
        l = next;
    }
    for (SimBody* b = bodies; b; ) {
        SimBody* next = b->next;
        b->detach();
        b = next;
    }
    for (SimJoint* j = joints; j; ) {
        SimJoint* next = j->next;
        j->detach();
        j = next;
    }
    release(contacts);
    release(broadphase);
    release(solver);
}
