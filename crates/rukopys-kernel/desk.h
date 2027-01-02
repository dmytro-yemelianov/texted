// The desk of an app for its window. Texts are UTF-8 and end with a zero; a returned text goes
// back to desk_drop. All functions may be called from any thread.
#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct Host Host;

void desk_drop(char *text);
char *desk_call(const Host *host, const char *call);  // JSON in, JSON out
// These return NULL when all is well, or what is wrong.
char *desk_keep(const Host *host, const char *path);
char *desk_recall(const Host *host, const char *path);
char *desk_serve(const Host *host, const char *path);
void desk_watch(const Host *host, void (*told)(void *with, uint64_t revision), void *with);
