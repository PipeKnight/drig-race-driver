// 0x00A76220: turns a path into an absolute one (relative paths start at the current directory)
// and removes its "." and ".." components.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

int FileSystem::normalize(const char* path, NameString* out, bool allow_wildcards)
{
    if (!is_valid_path(path, allow_wildcards))
        return neon_error(0x16, "\"%s\" is not a valid path", path);
    if (*path == '/') {
        out->assign(NameString(path));
    } else {
        out->assign(current_dir);
        str_append(out->text, path, out->capacity);
    }
    if (strchr(out->text, '.')) {
        PathToken* head = 0;
        char* copy = (char*)_alloca(neon_strlen(out->text) + 1);
        if (!copy)
            return neon_error(0xC, "Failed to allocate a token");
        str_copy(copy, out->text, neon_strlen(out->text) + 1);
        PathToken* tail = 0;
        for (char* name = strtok(copy, "/"); name; name = strtok(0, "/")) {
            PathToken* token = (PathToken*)_alloca(sizeof(PathToken));
            if (!token)
                return neon_error(0xC, "Failed to allocate a token");
            str_copy(token->name, name, sizeof token->name);
            token->next = 0;
            if (head) {
                token->prev = tail;
                tail->next = token;
            } else {
                token->prev = 0;
                head = token;
            }
            tail = token;
        }
        for (PathToken* token = head; token; token = token->next) {
            if (!neon_strncmp(token->name, "..", sizeof token->name)) {
                PathToken* parent = token->prev;
                if (!parent)
                    return neon_error(0x16, "Too many .. in path");
                if (parent->prev) {
                    parent->prev->next = token->next;
                    if (token->next)
                        token->next->prev = parent->prev;
                } else {
                    head = token->next;
                    if (head)
                        head->prev = 0;
                }
            } else if (!neon_strncmp(token->name, ".", sizeof token->name)) {
                if (token->prev)
                    token->prev->next = token->next;
                else
                    head = token->next;
                if (token->next)
                    token->next->prev = token->prev;
            }
        }
        out->assign(NameString(""));
        for (PathToken* token = head; token; token = token->next) {
            str_append(out->text, "/", out->capacity);
            str_append(out->text, token->name, out->capacity);
        }
    }
    return 0;
}
