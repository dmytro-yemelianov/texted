// What the window of Rukopys needs besides the desk.
#pragma once
#include "../rukopys-kernel/desk.h"

Host *rukopys_new(const char *hands);               // a folder with hands of one's own
// Ribbons as their count of points and the points, dots as 1, their middle and their radius;
// in millimetres. NULL if there is no ink.
float *rukopys_ink(const Host *host, size_t page, double seconds, bool trace, size_t *length);
void rukopys_drop_ink(float *ink, size_t length);
