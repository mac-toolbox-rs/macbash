#!/usr/bin/env python3
"""terminal-text.py: checks on this computer how Terminal keeps its text: what scrolls off, windows that change their
size, and full-screen programs. It compiles the part of terminal/terminal.c that has no Toolbox calls to speak of."""
import pathlib, subprocess, sys, tempfile
root = pathlib.Path(__file__).resolve().parent.parent
s = (root / 'terminal/terminal.c').read_text()
part = s[s.index('enum { COLS = 80'):s.index('/* ---- sessions ---- */')]
before = r'''
#include <assert.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/types.h>
#include <unistd.h>
typedef struct { short top, left, bottom, right; } Rect; typedef struct { int x; } WindowRecord, *WindowPtr, QDGlobals;
typedef int ControlRecord, *ControlHandle, *MenuHandle; typedef unsigned char Str255[256]; typedef char *Ptr;
typedef struct { unsigned short red, green, blue; } RGBColor;
enum { srcCopy, srcOr };
static size_t mac_text(const char *s, size_t n, unsigned char *out, size_t size) { n = n < size ? n : size; memcpy(out, s, n); return n; }  /* names.h */
static void RGBForeColor(void *c) { (void)c; }
static void RGBBackColor(void *c) { (void)c; }
#define TextMode(m) ((void)0)
#define MoveTo(x, y) ((void)(x), (void)(y))
#define DrawText(t, a, n) ((void)(t), (void)(a), (void)(n))
#define FrameRect(r) ((void)(r))
#define EraseRect(r) ((void)(r))
#define ClipRect(r) ((void)0)
#define SetRect(r, a, b, c, d) ((void)(r))
#define SetPort(w) ((void)(w))
#define SetWTitle(w, t) ((void)(w))
#define FrontWindow() ((WindowPtr)0)
#define SysBeep(n) ((void)(n))
#define HiliteControl(c, n) ((void)(c))
#define GetControlMaximum(c) 0
#define GetControlValue(c) 0
#define SetControlMaximum(c, n) ((void)(c))
#define SetControlValue(c, n) ((void)(c))
'''
after = r'''
static void type(struct session *s, const char *text, size_t n) { (void)s, (void)text, (void)n; }

static char joined[4 << 20];
/* All text, with the wrapped rows joined */
static char *all(struct session *s) {
  static char row[MOST_COLS]; static unsigned short look[MOST_COLS];
  long i, n = 0; int wrapped, k;
  for (i = 0; i < s->old.count + s->rows; i++) {
    if (i < s->old.count) fetch(&s->old, i, row, look, s->cols, &wrapped);
    else memcpy(row, TEXT(s, i - s->old.count), s->cols), wrapped = s->wrapped[i - s->old.count];
    memcpy(joined + n, row, s->cols); n += s->cols;
    for (k = 0; k < s->cols; k++) assert(i >= s->old.count || (look[k] == 0) || row[k] != 0);
    if (!wrapped) { while (n && joined[n - 1] == ' ') n--; joined[n++] = '\n'; }
  }
  while (n && joined[n - 1] == '\n') n--;
  joined[n] = 0;
  return joined;
}
static void shown(struct session *s) {          /* what the window has is what it should have */
  int v; draw(s);
  for (v = 0; v < s->rows; v++) {
    static char row[MOST_COLS]; static unsigned short look[MOST_COLS]; const char *t = row;
    if (v < s->back) fetch(&s->old, s->old.count - s->back + v, row, look, s->cols, NULL); else t = TEXT(s, v - s->back);
    assert(!memcmp(t, s->was + v * s->cols, s->cols));
  }
}
static struct session *fresh(int cols, int rows) {
  struct session *s = &sessions[0];
  free(s->look); free(s->old.data); memset(s, 0, sizeof *s); s->master = -1;
  assert(room_for(s, cols, rows) && (s->old.data = malloc(HISTORY))); forget(&s->old); reset(s); unknown(s);
  return s;
}
static int bad;
static void same(const char *what, const char *got, const char *want) {
  int ok = !strcmp(got, want); printf("%s: %s\n", what, ok ? "ok" : "FAILED");
  if (!ok) bad++, printf("  got  <%.600s>\n  want <%.600s>\n", got, want);
}
static void number(const char *what, long got, long want) {
  printf("%s: %s", what, got == want ? "ok\n" : "FAILED"); if (got != want) bad++, printf(" (%ld, not %ld)\n", got, want);
}
int main(void) {
  static char want[4 << 20], line[2000]; struct session *s = fresh(80, 24); long n = 0, i; int k;
  width = 6; height = 11;
  for (i = 0; i < 300; i++) {                   /* lines of many lengths, with colors */
    int len = (int)(i * 37 % 211);
    for (k = 0; k < len; k++) line[k] = (char)('a' + (i + k) % 26);
    line[len] = 0; if (i % 3 == 0) say(s, "\033[1;32m"); say(s, line); say(s, "\033[0m\r\n");
    memcpy(want + n, line, len); n += len; want[n++] = '\n';
  }
  say(s, "~ $ "); strcpy(want + n, "~ $");
  same("scrolled", all(s), want); shown(s);
  { static const int sizes[][2] = {{100, 40}, {20, 4}, {320, 200}, {81, 24}, {79, 23}, {80, 60}, {33, 7}, {80, 24}};
    for (k = 0; k < 8; k++) {
      char what[40]; resize(s, sizes[k][0], sizes[k][1]); sprintf(what, "%d by %d", sizes[k][0], sizes[k][1]);
      same(what, all(s), want); shown(s);
      number("  the cursor", !memcmp(TEXT(s, s->row), "~ $ ", 4) && s->col == 4, 1);
      number("  row numbers", s->pushed >= s->old.count, 1);
      look_back(s, 10); shown(s); look_back(s, 1L << 30); shown(s); look_back(s, 0);
    } }
  say(s, "vi\r\n"); strcat(want, " vi");
  say(s, "\033[?1049h\033[H\033[2Jfull screen\033[24;1Hlast\n\n\n"); shown(s);
  number("a full screen", !memcmp(TEXT(s, 0), "           ", 11), 1);
  resize(s, 50, 30); say(s, "\033[2J\033[Hagain"); shown(s); resize(s, 90, 12);
  say(s, "\033[?1049l"); same("and back", all(s), want); shown(s); number("  the cursor", s->col, 0);
  resize(s, 80, 24); same("at the old size", all(s), want);
  s = fresh(80, 24); say(s, "one\r\ntwo\r\n$ "); resize(s, 80, 50); number("few lines stay at the top", s->row, 2);
  resize(s, 40, 10); number("and in a small window", s->row, 2); resize(s, 80, 24);
  say(s, "\033[?1049hx\033[?1049l"); number("and after a full screen", s->row * 100 + s->col, 202); same("the text", all(s), "one\ntwo\n$");
  s = fresh(80, 24);                            /* the selection keeps its text */
  for (i = 0; i < 30; i++) sprintf(line, "line %ld\r\n", i), say(s, line);
  s->from = (s->pushed + 3) * s->cols; s->to = s->from + 7; memcpy(line, TEXT(s, 3), 7);
  for (i = 0; i < 100; i++) say(s, "more\r\n");
  { static char row[MOST_COLS]; static unsigned short look[MOST_COLS];
    fetch(&s->old, s->old.count - s->pushed + s->from / s->cols, row, look, 80, NULL); number("the selection", s->to - s->from == 7 && !memcmp(row, line, 7), 1); }
  look_back(s, 50); memcpy(line, s->was, 0); draw(s); memcpy(line, s->was, 80); say(s, "a\r\nb\r\nc\r\n"); draw(s);
  number("what is read stays in place", !memcmp(line, s->was, 80) && s->back == 53, 1);
  srand(1);                                     /* many more than there is room for, and anything at all */
  for (i = 0; i < 60000; i++) { sprintf(line, "%s%ld %*d\r\n", i % 7 ? "" : "\033[31mred\033[0m", i, (int)(i % 150), 5); say(s, line); }
  number("the oldest go", s->old.count > 1000 && s->old.end <= HISTORY && s->from == s->to, 1); shown(s);
  for (i = 0; i < 40000; i++) {
    static const char *const parts[] = {"\033[H", "\033[2J", "\033[K", "\r\n", "\n", "\033M", "\033[3;9r", "\033[r", "\033[?1049h", "\033[?1049l", "\033[5L", "\033[2M",
      "\033[7m", "\033[0m", "\033[4;60H", "\t", "\b", "\033[3P", "\033[4@", "\033[3J", "\033[99;999H", "\303\251", "word ", "\033c", "\033[9T", "\033[S", "\033[1J"};
    int c = rand() % 60; if (c < 27) say(s, parts[c]); else sprintf(line, "%0*d", rand() % 120 + 1, c), say(s, line);
    if (rand() % 50 == 0) resize(s, 20 + rand() % 301, 4 + rand() % 197);
    if (rand() % 20 == 0) look_back(s, rand() % 500), shown(s);
    if (rand() % 30 == 0) s->from = (s->pushed - s->old.count) * s->cols, s->to = s->from + rand() % 4000 % (1 + (s->old.count + s->rows) * s->cols);
    assert(s->row >= 0 && s->row < s->rows && s->col >= 0 && s->col <= s->cols && s->old.count <= s->pushed + 1000000);
  }
  look_back(s, 0); shown(s); number("anything at all", 1, 1);
  puts(bad ? "FAILED" : "all ok"); return bad != 0;
}
'''
with tempfile.TemporaryDirectory() as d:
    c = pathlib.Path(d) / 't.c'; c.write_text(before + part + after)
    subprocess.run(['clang', '-g', '-O1', '-fsanitize=address,undefined', '-fno-sanitize-recover=undefined', '-Wno-everything', '-o', f'{d}/t', str(c)], check=True)
    sys.exit(subprocess.run([f'{d}/t']).returncode)
