// Living handwriting. Texts are UTF-8 and end with a zero. A returned text belongs to the
// caller, who gives it to live_drop. The live_set… functions and live_replace return NULL
// when all is well, or what is wrong. Use one Live from one thread at a time.
#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif

typedef struct Live Live;

Live *live_new(void);
void live_free(Live *live);
void live_drop(char *text);

char *live_hands(void);                              // ["cursive", …]
char *live_set(Live *live, const char *options);     // JSON, see README.md
char *live_set_face(Live *live, const char *files);  // {"face": "…", "rules": "…", "letters": ["…"]}
char *live_set_text(Live *live, const char *text);
char *live_replace(Live *live, size_t from, size_t to, const char *text);  // places count characters
char *live_set_marked(Live *live, const char *text);  // with signs: ~~struck out~~
char *live_styles(void);                             // [["underline", "__", "__"], …]
char *live_style(Live *live, size_t from, size_t to, const char *name, bool on);
char *live_text(const Live *live);

char *live_page(Live *live);                         // JSON: rows, strokes, time
char *live_path(Live *live, double seconds);         // an SVG path; INFINITY for all of it
char *live_svg(Live *live);
char *live_tools(void);                              // ["pen", "ballpoint", …]
char *live_grain(Live *live, const char *id);        // an SVG <pattern> to fill the path with, or ""
char *live_frame(Live *live, double now, bool *moving);  // the path while the text is typed

typedef struct {
  uint8_t *data;       // rows of red, green, blue and cover; live_take_back(data, length) frees it
  size_t length;
  uint32_t width, height;
  float place[4];      // around the field, in the unit of the options: left, top, width, height
} LivePicture;
void live_take_back(uint8_t *room, size_t length);
// The text as a real pen leaves it. `real` is JSON, see README.md; without `sheet` only the ink.
char *live_picture(Live *live, const char *real, bool sheet, LivePicture *out);
/* How an arm moves while it writes the text, as JSON for web/arm.html; the text goes to out. */
char *live_arm(Live *live, const char *real, char **out);

#ifdef __cplusplus
}
#endif
