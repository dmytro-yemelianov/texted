// The desk of Rukopys for a window. Texts are UTF-8 and end with a zero; a returned text goes
// back to rukopys_drop. All functions may be called from any thread.
#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct Host Host;

Host *rukopys_new(const char *hands);               // a folder with hands of one's own
void rukopys_drop(char *text);
char *rukopys_call(const Host *host, const char *call);  // JSON in, JSON out
// Ribbons as their count of points and the points, dots as 1, their middle and their radius;
// in millimetres. NULL if there is no ink.
float *rukopys_ink(const Host *host, size_t page, double seconds, bool trace, size_t *length);
void rukopys_drop_ink(float *ink, size_t length);
// These return NULL when all is well, or what is wrong.
char *rukopys_keep(const Host *host, const char *path);
char *rukopys_recall(const Host *host, const char *path);
char *rukopys_serve(const Host *host, const char *path);
void rukopys_watch(const Host *host, void (*told)(void *with, uint64_t revision), void *with);
