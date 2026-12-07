// 0x00B26800: the node factory creates a node of one fixed type, deletes it when it
// is not ready (status 13) or when finishing fails, and reports the status.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).

class LoadedNode
{
public:
    virtual void reserved0();
    virtual void reserved1();
    virtual ~LoadedNode();

    int fields[7];
    int ready; // +0x20
};

extern const int g_node_type_a; // 0xF59488

class NodeFactory
{
public:
    LoadedNode* create(const int* type, int key, int* status); // 0xBA5070
    int finish(LoadedNode* node); // 0xBA5AF0
    LoadedNode* load_type_a(int key, int* status_out);
};

LoadedNode* NodeFactory::load_type_a(int key, int* status_out)
{
    int status = 0;
    LoadedNode* node = create(&g_node_type_a, key, &status);
    if (node) {
        if (!node->ready) {
            delete node;
            node = 0;
            status = 13;
        } else {
            status = finish(node);
            if (status != 0) {
                delete node;
                node = 0;
            }
        }
    }
    if (status_out)
        *status_out = status;
    return node;
}
