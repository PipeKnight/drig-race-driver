// 0x00A66BB0, 0x00A66C30, 0x00A66D50: a locked FIFO of ints: peek, push and pop.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy: push 78.24%, the out-of-memory tail call sits between the two queue branches.
#include "b1A.h"

bool IntQueue::peek(int* out)
{
    bool ok;
    lock.enter();
    QueueNode* node = head;
    if (node) {
        *out = node->value;
        ok = true;
    } else {
        ok = false;
    }
    lock.leave();
    return ok;
}

int IntQueue::push(int value)
{
    QueueNode* node = (QueueNode*)alloc(sizeof(QueueNode), 1);
    if (node) {
        node->next = 0;
        node->value = value;
        lock.enter();
        if (head)
            tail->next = node;
        else
            head = node;
        tail = node;
        lock.leave();
        return 0;
    }
    return neon_fail(12);
}

bool IntQueue::pop(int* out)
{
    bool ok;
    QueueNode* node = 0;
    lock.enter();
    if (head) {
        node = head;
        head = node->next;
        ok = true;
    } else {
        ok = false;
    }
    lock.leave();
    if (node) {
        *out = node->value;
        release(node);
    }
    return ok;
}
