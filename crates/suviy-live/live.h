// Living handwriting. Texts are UTF-8 and end with a zero. A returned text belongs to the
// caller, who gives it to live_drop. The live_set… functions and live_replace return NULL
// when all is well, or what is wrong. Use one Live from one thread at a time.
#pragma once
#include <stdbool.h>
#include <stddef.h>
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

#ifdef __cplusplus
}
#endif
