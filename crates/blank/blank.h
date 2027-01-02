// What the window of Blank needs besides the desk.
#pragma once
#include "../rukopys-kernel/desk.h"

Host *blank_new(const char *hands);  // a folder with hands of one's own
// The sheets as a PDF, without fields. NULL if they cannot be laid out.
unsigned char *blank_sheets(const Host *host, size_t *length);
void blank_drop_sheets(unsigned char *data, size_t length);
