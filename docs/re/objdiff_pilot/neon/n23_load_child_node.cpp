// 0x00B83C40: a model loader creates a child scene node by name through the
// parent's node factory, attaches it on success and binds it to the loader.
// Hand-written for the objdiff matching trial (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (99%): the original reads the link key through the pointer the call
// returns; the named-local, temporary, reference and accessor forms tried all
// read it from the stack home (register/schedule wall).

class LoadedNode;
class ModelLoader;

class NodeLink
{
public:
    ~NodeLink(); // 0xBA5A20

    char path[0x80];
    int key; // +0x80
};

class NodeFactory
{
public:
    LoadedNode* create(const int* type, int key, int* status); // 0xBA5070
    int finish(LoadedNode* node); // 0xBA5AF0
};

NodeLink node_link_by_name(NodeFactory* factory, const char* name); // 0xBA5950

class SceneNode
{
public:
    void attach_child(LoadedNode* child); // 0xBA1280

    int header[6];
    NodeFactory* factory; // +0x18
};

class LoadedNode
{
public:
    virtual void reserved0();
    virtual void reserved1();
    virtual ~LoadedNode();

    void set_lod_group(int group); // 0xB0B370
    void bind_loader(ModelLoader* loader); // 0xB0AD00

    int fields[7];
    int ready; // +0x20
};

struct LoaderContext
{
    char state[0x2024];
    int lod_group; // +0x2024
};

struct LoaderOwner
{
    char state[0xBC];
    LoaderContext* context; // +0xBC
};

extern const int g_scene_node_type; // 0xF45AD0

class ModelLoader
{
public:
    void ensure_loaded(); // 0xB83A30
    LoadedNode* load_child(SceneNode* parent, const char* name);

    int header[2];
    LoaderOwner* owner; // +0x08
    int fields[5];
    int loaded; // +0x20

    int is_loaded() const { return loaded; }
};

LoadedNode* ModelLoader::load_child(SceneNode* parent, const char* name)
{
    if (!is_loaded())
        ensure_loaded();

    LoadedNode* node;
    {
        NodeLink link = node_link_by_name(parent->factory, name);
        NodeFactory* factory = parent->factory;
        int status = 0;
        node = factory->create(&g_scene_node_type, link.key, &status);
        if (node) {
            if (!node->ready) {
                delete node;
                node = 0;
                status = 13;
            } else {
                status = factory->finish(node);
                if (status != 0) {
                    delete node;
                    node = 0;
                } else {
                    parent->attach_child(node);
                }
            }
        }
    }
    node->set_lod_group(owner->context->lod_group);
    node->bind_loader(this);
    return node;
}
