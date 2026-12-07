// 0xB848E0: constructor of a chunk cursor over a data stream: the stream member at +0x1C
// is built from the source, then the cursor records the stream's size, reads two header
// words through a small reader and records the stream position after them.
struct DataSource;

class DataStream {
public:
    DataStream(DataSource* source);                  // 0xA96F60
    ~DataStream();
    virtual void v00(); virtual void v04(); virtual void v08(); virtual void v0c();
    virtual void v10(); virtual void v14(); virtual void v18(); virtual void v1c();
    virtual void v20(); virtual void v24(); virtual void v28(); virtual void v2c();
    virtual void v30(); virtual void v34(); virtual void v38(); virtual void v3c();
    virtual void v40(); virtual void v44();
    virtual int size();                              // +0x48
    virtual int position();                          // +0x4C
    char pad04[0x10];
};

struct StreamReader {
    DataStream* stream;
    int status;                                      // +0x04
    StreamReader(DataStream* s);                     // 0xB82E50
    void read(int* value);                           // 0xB82FC0
};

class ChunkCursor {
public:
    int chunk;
    int offset;                                      // +0x04
    int size;                                        // +0x08
    int consumed;                                    // +0x0C
    int tag;                                         // +0x10
    int length;                                      // +0x14
    int data_start;                                  // +0x18
    DataStream stream;                               // +0x1C
    ChunkCursor(DataSource* source);
};

ChunkCursor::ChunkCursor(DataSource* source) : chunk(0), stream(source)
{
    offset = 0;
    size = stream.size();
    consumed = 0;
    StreamReader reader(&stream);
    reader.read(&tag);
    reader.read(&length);
    data_start = stream.position();
}
