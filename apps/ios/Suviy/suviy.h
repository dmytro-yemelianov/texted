// The editor, written in Rust: crates/suviy-ios. Main thread only, except the wake callback.
#ifndef SUVIY_H
#define SUVIY_H
#include <stdbool.h>
#include <stdint.h>

typedef struct SuviyReader SuviyReader;
typedef struct {
  bool again;    // draw again on the next screen refresh
  double after;  // otherwise after this many seconds, or when woken
} SuviyNext;

// Opens a file on a CAMetalLayer; null and a message in `error` if it cannot draw.
SuviyReader *suviy_open(void *layer, uint32_t width, uint32_t height, double scale,
                        const char *settings, const char *file,
                        void (*wake)(uint64_t id), uint64_t id, char **error);
void suviy_close(SuviyReader *reader);
SuviyNext suviy_frame(SuviyReader *reader);
void suviy_resize(SuviyReader *reader, uint32_t width, uint32_t height);
// Moves the page up by `dy` pixels; false at that end of the text.
bool suviy_scroll(SuviyReader *reader, double dy);
uint16_t suviy_zoom(SuviyReader *reader);
void suviy_set_zoom(SuviyReader *reader, uint16_t percent);
void suviy_set_dark(SuviyReader *reader, bool dark);
// The paper's colour, 0xRRGGBB.
uint32_t suviy_paper(SuviyReader *reader);
void suviy_set_active(SuviyReader *reader, bool active);
float suviy_progress(SuviyReader *reader);
// A message to show, or null; free it with suviy_free.
char *suviy_take_error(SuviyReader *reader);
void suviy_free(char *text);

#endif
