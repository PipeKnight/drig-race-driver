// 0x00A67790-0x00A67CE1: element cursor that reads either a parsed tree or a packed table:
// text, name, attributes, element counts, bool attributes, next and rewind.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (24%): rewind only; VC8 inlines name() into its tree loop, the original calls it.
#include "b1A.h"

const char* XmlCursor::text()
{
    if (node) {
        XmlNode* child = node->first_child;
        if (child && child->type == 4) {
            if (child->has_text)
                return child->text;
            return "";
        }
    } else if (table && index < count) {
        DbRow row = table->row(base + index);
        return table->string(row.value);
    }
    return 0;
}

const char* XmlCursor::name()
{
    if (node) {
        if (node->has_text)
            return node->text;
        return "";
    }
    if (table && index < count)
    {
        DbRow row = table->row(base + index);
        return table->string(row.name);
    }
    return 0;
}

const char* XmlCursor::attribute_name(int n)
{
    XmlNode* nd = node;
    if (nd) {
        XmlAttr* head = &nd->attrs;
        XmlAttr* a = head->link;
        if (a != head && a) {
            do {
                if (n-- == 0)
                    break;
                a = a->next();
            } while (a);
            if (a) {
                if (a->has_name)
                    return a->name;
                return "";
            }
        }
    } else if (table && index < count) {
        DbRow row = table->row(base + index);
        if (n < row.attr_count)
            return table->string(table->cell(row.first_attr + n).name);
    }
    return 0;
}

int XmlCursor::element_count()
{
    int n = 0;
    if (node) {
        for (XmlNode* c = node->first_element(); c; c = c->next_element())
            n++;
        return n;
    }
    if (table && index < count)
        return table->row(base + index).element_count;
    return 0;
}

int XmlCursor::attribute_count()
{
    int n = 0;
    XmlNode* nd = node;
    if (nd) {
        XmlAttr* head = &nd->attrs;
        XmlAttr* a = head->link;
        if (a != head && a) {
            do {
                n++;
                a = a->next();
            } while (a);
        }
    } else if (table && index < count) {
        return table->row(base + index).attr_count;
    }
    return n;
}

const char* XmlCursor::attribute_value(int n)
{
    XmlNode* nd = node;
    if (nd) {
        XmlAttr* head = &nd->attrs;
        XmlAttr* a = head->link;
        if (a != head && a) {
            do {
                if (n-- == 0)
                    break;
                a = a->next();
            } while (a);
            if (a) {
                if (a->has_value)
                    return a->value;
                return "";
            }
        }
    } else if (table && index < count) {
        DbRow row = table->row(base + index);
        if (n < row.attr_count)
            return table->string(table->cell(row.first_attr + n).value);
    }
    return 0;
}

const char* XmlCursor::find_attribute(const char* name)
{
    if (node)
        return node->find_attribute(name);
    if (table && index < count) {
        DbRow row = table->row(base + index);
        for (int i = 0; i < row.attr_count; i++) {
            DbCell cell = table->cell(row.first_attr + i);
            if (neon_strcmp(name, table->string(cell.name)) == 0)
                return table->string(cell.value);
        }
    }
    return 0;
}

bool XmlCursor::get_bool(const char* name, bool* out)
{
    const char* s = find_attribute(name);
    if (s) {
        if (neon_stricmp(s, "true") == 0) {
            *out = true;
            return true;
        }
        if (neon_stricmp(s, "false") == 0) {
            *out = false;
            return true;
        }
    }
    return false;
}

bool XmlCursor::next()
{
    if (node) {
        if (filter)
            node = node->next_element(filter);
        else
            node = node->next_element();
        return node != 0;
    }
    if (!table)
        return false;
    index++;
    if (filter) {
        while (index < count) {
            if (neon_strcmp(filter, name()) == 0)
                return true;
            index++;
        }
    } else if (index < count) {
        return true;
    }
    index = count;
    return false;
}

void XmlCursor::rewind()
{
    if (first) {
        node = first;
        if (filter) {
            while (neon_strcmp(filter, name()) != 0) {
                node = node->next_element();
                if (!node)
                    return;
            }
        }
    } else if (table) {
        index = 0;
        if (filter) {
            while (index < count) {
                if (neon_strcmp(filter, name()) == 0)
                    return;
                index++;
            }
        }
    }
}
