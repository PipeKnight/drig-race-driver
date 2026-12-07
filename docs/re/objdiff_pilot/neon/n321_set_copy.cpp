// 0x00B25670: copies a subtree below a parent node; a failed allocation frees what was built.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (85.71%): all 146 reference bytes match; the catch(...) funclet that MSVC places
// after the ret falls outside the reference symbol bounds (tool-bounds wall).
#include "b1C.h"

SetNode* BodySet::copy(SetNode* root, SetNode* where)
{
    SetNode* new_root = head;
    if (!root->is_nil) {
        SetNode* node = buy_node(head, where, head, root->value, root->color);
        if (new_root->is_nil)
            new_root = node;
        try {
            node->left = copy(root->left, node);
            node->right = copy(root->right, node);
        } catch (...) {
            erase_tree(new_root);
            throw;
        }
    }
    return new_root;
}
