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
// Whether a pen writes each new letter, or letters appear at once.
void suviy_set_pen(SuviyReader *reader, bool writes);
// Whether someone writes now; the signs of styles show around the caret only then.
void suviy_set_editing(SuviyReader *reader, bool editing);
void suviy_set_dark(SuviyReader *reader, bool dark);
// The hand and the ink the text is written with; -1 if it is neither of these. A name is null
// after the last one; free it with suviy_free.
int32_t suviy_hand(SuviyReader *reader);
void suviy_set_hand(SuviyReader *reader, uintptr_t hand);
char *suviy_hand_name(uintptr_t hand);
// Gives `take` each closed outline of the hand's name, `count` pairs of x and y in a line `size`
// high, to be filled together.
void suviy_sample(uintptr_t hand, float size, void *context,
                  void (*take)(void *context, const float *points, uintptr_t count));
int32_t suviy_ink(SuviyReader *reader);
void suviy_set_ink(SuviyReader *reader, uintptr_t ink);
char *suviy_ink_name(uintptr_t ink);
uint32_t suviy_ink_colour(SuviyReader *reader, uintptr_t ink);  // on this paper, 0xRRGGBB
// What the hand writes with: its own pen, a ballpoint, a gel pen or a pencil.
uintptr_t suviy_tool(SuviyReader *reader);
void suviy_set_tool(SuviyReader *reader, uintptr_t tool);
char *suviy_tool_name(uintptr_t tool);
// Gives `take` a letter by the tool: the ink on each pixel, row by row, in a line `size` high.
void suviy_tool_sample(uintptr_t tool, float size, void *context,
                       void (*take)(void *context, const uint8_t *ink, uintptr_t width, uintptr_t height));
// The paper: plain, lines or squares; warm is 1, white 0, another colour -1.
uintptr_t suviy_ruling(SuviyReader *reader);
void suviy_set_ruling(SuviyReader *reader, uintptr_t ruling);
char *suviy_ruling_name(uintptr_t ruling);
int32_t suviy_warm(SuviyReader *reader);
void suviy_set_warm(SuviyReader *reader, bool warm);
// The reader's own hand, made of letters written on the screen. It is the last in the list
// of hands once it has a letter.
typedef struct SuviyOwn SuviyOwn;
SuviyOwn *suviy_own_open(const char *settings);
void suviy_own_close(SuviyOwn *own);
char *suviy_own_letters(void);
uintptr_t suviy_own_takes(const SuviyOwn *own, uint32_t letter);
// Points are x, y up from the line in heights of a small letter, and pressure. Both return null or what went wrong.
char *suviy_own_add(SuviyOwn *own, uint32_t letter, const float (*points)[3], const uintptr_t *lengths, uintptr_t tracks);
char *suviy_own_take_back(SuviyOwn *own, uint32_t letter);
void suviy_own_sample(const SuviyOwn *own, float size, void *context,
                      void (*take)(void *context, const float *points, uintptr_t count));
// How far capitals sweep out; -1 if this hand's capitals do not.
int32_t suviy_flourishes(SuviyReader *reader);
void suviy_set_flourishes(SuviyReader *reader, uintptr_t flourishes);
char *suviy_flourishes_name(uintptr_t flourishes);
// The paper's colour, 0xRRGGBB.
uint32_t suviy_paper(SuviyReader *reader);
void suviy_set_active(SuviyReader *reader, bool active);
float suviy_progress(SuviyReader *reader);
// Saving. The system writes the file; the editor knows its encoding and line endings.
bool suviy_unsaved(SuviyReader *reader);
// Gives the file's bytes to `take`, which must copy them. Returns whether they had to become
// UTF-8 because the old encoding cannot hold the text. `done` is false if there is no text yet.
bool suviy_contents(SuviyReader *reader, void *context,
                    void (*take)(void *context, const uint8_t *bytes, uintptr_t length), bool *done);
void suviy_written(SuviyReader *reader, const char *path);
void suviy_reread(SuviyReader *reader, const char *path);

// Writing. Places in the text count UTF-16 units; boxes are in pixels.
// Edits are done when these functions return.
typedef struct { float x, y, width, height; } SuviyBox;
typedef struct { uintptr_t start, end; } SuviyRange;
uintptr_t suviy_length(SuviyReader *reader);
char *suviy_text(SuviyReader *reader, uintptr_t start, uintptr_t end);  // free it with suviy_free
SuviyRange suviy_selected(SuviyReader *reader);
bool suviy_select(SuviyReader *reader, uintptr_t start, uintptr_t end);
bool suviy_write(SuviyReader *reader, const char *letters);
bool suviy_erase(SuviyReader *reader);
bool suviy_replace(SuviyReader *reader, uintptr_t start, uintptr_t end, const char *letters);
// Lines drawn by hand: under, through and around words. The name is null after the last style.
char *suviy_style_name(SuviyReader *reader, uintptr_t style);  // free it with suviy_free
// On the selection or the word at the caret; the second time takes it away.
bool suviy_style(SuviyReader *reader, uintptr_t style);
bool suviy_clear_styles(SuviyReader *reader);
// The styles all of the selection has, or the place of the caret, a bit for each.
uint32_t suviy_styles_here(SuviyReader *reader);
bool suviy_styled(SuviyReader *reader);  // there is a style to clear
bool suviy_can_undo(SuviyReader *reader);
bool suviy_can_redo(SuviyReader *reader);
bool suviy_undo(SuviyReader *reader);
bool suviy_redo(SuviyReader *reader);
// A caret outside the page has a box above or below it.
SuviyBox suviy_caret(SuviyReader *reader, uintptr_t at);
uintptr_t suviy_boxes(SuviyReader *reader, uintptr_t start, uintptr_t end, SuviyBox *boxes, uintptr_t room);
uintptr_t suviy_nearest(SuviyReader *reader, float x, float y);
void suviy_cover(SuviyReader *reader, float pixels);
bool suviy_reveal(SuviyReader *reader);

// A message to show, or null; free it with suviy_free.
char *suviy_take_error(SuviyReader *reader);
void suviy_free(char *text);

#endif
