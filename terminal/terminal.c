/* Terminal: windows with a shell in each, on Mac OS 9.
 *
 * Every window is a session of its own: a terminal (openpty) and the program bin/bash on it, beside this program. Closing the window closes the terminal, and that ends what runs on it (SIGHUP). The programs of a
 * session run in the background; the windows, the menus and the keys are here.
 *
 * The state is in static memory. The text of a session is in two blocks of its own: the screen, and what has scrolled
 * off its top, which is HISTORY bytes in every session, so windows that come and go leave no holes of odd sizes. */
#include <AppleEvents.h>
#include <Appearance.h>
#include <Controls.h>
#include <Dialogs.h>
#include <Events.h>
#include <Files.h>
#include <Folders.h>
#include <Fonts.h>
#include <Memory.h>
#include <Menus.h>
#include <Navigation.h>
#include <OSUtils.h>
#include <Quickdraw.h>
#include <Scrap.h>
#include <Sound.h>
#include <TextEdit.h>
#include <ToolUtils.h>
#include <Windows.h>
#include <errno.h>
#include <fcntl.h>
#include <macspawn.h>
#include <pty.h>
#include <pwd.h>
#include <signal.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>
#include "finder.h"
#include "names.h"

enum { COLS = 80, ROWS = 24, MARGIN = 4, SESSIONS = 12, NOTES = 16 };    /* COLS, ROWS: of a new window */
enum { LEAST_COLS = 20, LEAST_ROWS = 4, MOST_COLS = 320, MOST_ROWS = 200, BAR = 15 };
enum { HISTORY = 200 * 1024 };  /* about 4000 lines */
enum { M_APPLE = 128, M_FILE, M_EDIT, M_WINDOW, M_SSH, M_TEXT };
enum { F_NEW = 1, F_CLOSE, F_QUIT = 4 };
enum { E_UNDO = 1, E_CUT = 3, E_COPY, E_PASTE, E_CLEAR, E_ALL = 8 };
enum { Z_SYSTEM = 1, Z_FIRST = 3 };     /* then the sizes, a line, Larger and Smaller */
enum { S_ENABLE = 1, S_INSTALL, S_ALLOW = 4, S_KEYS = 6, S_TAKE, S_COPY };

/* A cell's look: a color (0 to 15) when COLOR is set, bold, inverse, and in the high byte the color behind it when
   BACK is set. */
enum { COLOR = 0x10, BOLD = 0x20, INVERSE = 0x40, BACK = 0x80, BEHIND = 0xF00, FRAME = 0x1000, UNKNOWN = 0xFFFF };

/* The rows that have scrolled off, the oldest first, one after the other: each is its size in bytes, its length in
   cells (with WRAPPED, when the line goes on in the next row), the number of runs of one look, the runs, the text, and
   the size again, for the way back. Spaces at the end of a line are left out. */
struct history {
  char *data;
  long start, end;              /* in bytes */
  long count;                   /* rows */
  long near, near_at;           /* a row that was looked for, and its place; near is -1 if there is none */
};
enum { WRAPPED = 0x8000 };

struct session {
  WindowRecord record;
  int used, active;
  int master;                   /* -1: the program has ended, and the window shows why */
  pid_t pid;
  unsigned long began;
  int cols, rows;
  int want_cols, want_rows;     /* the size that the user gave it: with large letters fewer may fit on the screen */
  char *text;                   /* the screen, in MacRoman: rows of cols cells. The start of the block of all these: */
  unsigned short *look;
  char *was;                    /* what the window shows */
  unsigned short *was_look;
  char dirty[MOST_ROWS], wrapped[MOST_ROWS];
  struct history old;
  long pushed;                  /* rows that have gone into old: the number of the screen's first row */
  long back;                    /* so many rows of old are in the window, above the screen's */
  int alt;                      /* a full-screen program has the screen: the shell's is at the end of old */
  int main_col;                 /* and its cursor's column */
  int kept, below;              /* of rows put into old by stow: how many, and how many come after the cursor's */
  ControlHandle bar;
  int row, col, attr, top, bottom, hidden, nowrap;
  int saved_row, saved_col, saved_attr;
  int esc, params, param[8], private;   /* an escape sequence that has begun */
  char title[64];
  int titled;
  unsigned char u8[4];          /* a character that has begun */
  int u8have, u8need;
  long from, to;                /* the selection: cells from <= i < to, none when equal; a cell is its row's number
                                   (of pushed) times cols, plus its column */
};
char *__mac_folder_path(short vol, long dir, char *buf, size_t size);   /* the SDK's: a folder's path, as programs write it */

static struct session sessions[SESSIONS];
static pid_t ended[NOTES];      /* closed, and not waited for yet */

static char *paste;             /* what is still to be typed, and where */
static size_t paste_at, paste_size;
static struct session *paste_to;

static QDGlobals screen;
static MenuHandle file_menu, edit_menu, text_menu, window_menu, ssh_menu;
static int width, height, ascent, leading, quitting, blink = 1;      /* of a character, in the size that is used now */
static const short sizes[] = {9, 10, 12, 14, 18, 24, 36};
enum { SIZES = sizeof sizes / sizeof *sizes, Z_LARGER = Z_FIRST + SIZES + 1, Z_SMALLER };
static int chosen, size_now;    /* the size from the menu, 0: the system's; and the one that is used */
static unsigned long blinked;

/* The Unicode characters of MacRoman's 0x80 to 0xFF (Apple's ROMAN.TXT) */
static const unsigned short roman_hi[128] = {
  0x00C4, 0x00C5, 0x00C7, 0x00C9, 0x00D1, 0x00D6, 0x00DC, 0x00E1, 0x00E0, 0x00E2, 0x00E4, 0x00E3, 0x00E5, 0x00E7, 0x00E9, 0x00E8,
  0x00EA, 0x00EB, 0x00ED, 0x00EC, 0x00EE, 0x00EF, 0x00F1, 0x00F3, 0x00F2, 0x00F4, 0x00F6, 0x00F5, 0x00FA, 0x00F9, 0x00FB, 0x00FC,
  0x2020, 0x00B0, 0x00A2, 0x00A3, 0x00A7, 0x2022, 0x00B6, 0x00DF, 0x00AE, 0x00A9, 0x2122, 0x00B4, 0x00A8, 0x2260, 0x00C6, 0x00D8,
  0x221E, 0x00B1, 0x2264, 0x2265, 0x00A5, 0x00B5, 0x2202, 0x2211, 0x220F, 0x03C0, 0x222B, 0x00AA, 0x00BA, 0x03A9, 0x00E6, 0x00F8,
  0x00BF, 0x00A1, 0x00AC, 0x221A, 0x0192, 0x2248, 0x2206, 0x00AB, 0x00BB, 0x2026, 0x00A0, 0x00C0, 0x00C3, 0x00D5, 0x0152, 0x0153,
  0x2013, 0x2014, 0x201C, 0x201D, 0x2018, 0x2019, 0x00F7, 0x25CA, 0x00FF, 0x0178, 0x2044, 0x20AC, 0x2039, 0x203A, 0xFB01, 0xFB02,
  0x2021, 0x00B7, 0x201A, 0x201E, 0x2030, 0x00C2, 0x00CA, 0x00C1, 0x00CB, 0x00C8, 0x00CD, 0x00CE, 0x00CF, 0x00CC, 0x00D3, 0x00D4,
  0xF8FF, 0x00D2, 0x00DA, 0x00DB, 0x00D9, 0x0131, 0x02C6, 0x02DC, 0x00AF, 0x02D8, 0x02D9, 0x02DA, 0x00B8, 0x02DD, 0x02DB, 0x02C7,
};

static struct session *session_of(WindowPtr w) {
  int i;
  for (i = 0; i < SESSIONS; i++)
    if (sessions[i].used && w == (WindowPtr)&sessions[i].record)
      return &sessions[i];
  return NULL;
}

static struct session *front(void) {
  return session_of(FrontWindow());
}

/* ---- colors ---- */

static RGBColor colors[16] = {
  {0x0000, 0x0000, 0x0000}, {0xAAAA, 0x0000, 0x0000}, {0x0000, 0x7000, 0x0000}, {0x8800, 0x5500, 0x0000},
  {0x0000, 0x0000, 0xAAAA}, {0x9000, 0x0000, 0x9000}, {0x0000, 0x7000, 0x8000}, {0x6666, 0x6666, 0x6666},
  {0x5555, 0x5555, 0x5555}, {0xDD00, 0x1100, 0x1100}, {0x0000, 0x8800, 0x0000}, {0xAA00, 0x7700, 0x0000},
  {0x2200, 0x4400, 0xEE00}, {0xBB00, 0x2200, 0xBB00}, {0x0000, 0x8800, 0x9900}, {0x4444, 0x4444, 0x4444},
};
/* The colors behind text. Those above are darker, to be read on white. */
static RGBColor papers[16] = {
  {0x0000, 0x0000, 0x0000}, {0xCC00, 0x0000, 0x0000}, {0x3300, 0x9900, 0x3300}, {0xFF00, 0xCC00, 0x0000},
  {0x3300, 0x6600, 0xCC00}, {0x9900, 0x3300, 0x9900}, {0x0000, 0x9900, 0x9900}, {0xCC00, 0xCC00, 0xCC00},
  {0x6666, 0x6666, 0x6666}, {0xFF00, 0x6600, 0x6600}, {0x6600, 0xCC00, 0x6600}, {0xFF00, 0xFF00, 0x6600},
  {0x6600, 0x9900, 0xFF00}, {0xFF00, 0x6600, 0xFF00}, {0x6600, 0xFF00, 0xFF00}, {0xFFFF, 0xFFFF, 0xFFFF},
};
static RGBColor black = {0, 0, 0}, white = {0xFFFF, 0xFFFF, 0xFFFF};

static int within(int v, int n) {
  return v < 0 ? 0 : v >= n ? n - 1 : v;
}

/* ---- the rows that have scrolled off ---- */

static unsigned short *at_byte(const struct history *h, long at) {
  return (unsigned short *)(h->data + at);
}

static void forget(struct history *h) {
  h->start = h->end = h->count = 0;
  h->near = -1;
}

/* Where row i is, 0 being the oldest */
static long find(struct history *h, long i) {
  long k, at;
  if (h->near >= 0 && labs(i - h->near) <= h->count - i) {
    k = h->near;
    at = h->near_at;
  } else {
    k = h->count;
    at = h->end;
  }
  for (; k < i; k++)
    at += *at_byte(h, at);
  for (; k > i; k--)
    at -= *at_byte(h, at - 2);
  h->near = i;
  h->near_at = at;
  return at;
}

/* Row i, as n cells; gives its length. */
static int fetch(struct history *h, long i, char *text, unsigned short *look, int n, int *wrapped) {
  unsigned short *p = at_byte(h, find(h, i));
  int len = p[1] & ~WRAPPED, runs = p[2], c = 0, k;
  if (wrapped)
    *wrapped = (p[1] & WRAPPED) != 0;
  for (k = 0, p += 3; k < runs; k++, p += 2) {
    int m = p[0];
    while (m-- && c < n)
      look[c++] = p[1];
  }
  while (c < n)
    look[c++] = 0;
  k = len < n ? len : n;
  memcpy(text, p, (size_t)k);
  memset(text + k, ' ', (size_t)(n - k));
  return len;
}

/* Adds a row. When there is no room, the oldest quarter goes. */
static void push(struct history *h, const char *text, const unsigned short *look, int len, int wrapped) {
  unsigned short *p, *runs;
  long size;
  int c;
  if (!wrapped)
    while (len && text[len - 1] == ' ' && !look[len - 1])
      len--;
  if (h->end + 8 + 5L * len + 2 > HISTORY) {
    long at = h->start;
    while (h->count && at - h->start < HISTORY / 4) {
      at += *at_byte(h, at);
      h->count--;
    }
    memmove(h->data, h->data + at, (size_t)(h->end - at));
    h->end -= at;
    h->start = 0;
    h->near = -1;
  }
  p = at_byte(h, h->end);
  p[1] = (unsigned short)(len | (wrapped ? WRAPPED : 0));
  p[2] = 0;
  runs = p + 3;
  for (c = 0; c < len && !look[c]; c++)
    ;
  if (c < len)
    for (c = 0; c < len; runs += 2, p[2]++) {
      int from = c;
      while (c < len && look[c] == look[from])
        c++;
      runs[0] = (unsigned short)(c - from);
      runs[1] = look[from];
    }
  memcpy(runs, text, (size_t)len);
  size = (char *)runs - (char *)p + ((len + 1) & ~1) + 2;
  p[0] = (unsigned short)size;
  h->end += size;
  *at_byte(h, h->end - 2) = (unsigned short)size;
  h->count++;
}

/* Takes the newest row away. */
static void pop(struct history *h) {
  if (h->count) {
    h->end -= *at_byte(h, h->end - 2);
    h->count--;
    h->near = -1;
  }
}

/* ---- drawing ---- */

#define TEXT(s, r) ((s)->text + (r) * (s)->cols)
#define LOOK(s, r) ((s)->look + (r) * (s)->cols)

/* Row r of the screen is to be drawn. */
static void mark(struct session *s, int r) {
  if (r + s->back < s->rows)
    s->dirty[r + s->back] = 1;
}

/* Draws what has changed in row v of the window. */
static void draw_row(struct session *s, int v) {
  static char old_text[MOST_COLS];
  static unsigned short look[MOST_COLS];
  const char *text;
  char *was = s->was + v * s->cols;
  unsigned short *was_look = s->was_look + v * s->cols;
  long number = s->pushed - s->back + v, row = number * s->cols;
  int r = (int)(v - s->back), c, first, last;
  short y = (short)(MARGIN + v * height);
  Rect box, edge;
  if (r < 0) {
    fetch(&s->old, s->old.count - s->back + v, old_text, look, s->cols, NULL);
    text = old_text;
  } else {
    text = TEXT(s, r);
    memcpy(look, LOOK(s, r), (size_t)s->cols * sizeof *look);
  }
  if (s->from < row + s->cols && s->to > row)
    for (c = 0; c < s->cols; c++)
      if (row + c >= s->from && row + c < s->to)
        look[c] ^= INVERSE;
  if (r == s->row && !s->hidden && s->master >= 0 && (blink || !s->active))
    look[s->col < s->cols ? s->col : s->cols - 1] ^= s->active ? INVERSE : FRAME;
  for (first = 0; first < s->cols && text[first] == was[first] && look[first] == was_look[first]; first++)
    ;
  if (first == s->cols)
    return;
  for (last = s->cols; text[last - 1] == was[last - 1] && look[last - 1] == was_look[last - 1]; last--)
    ;
  memcpy(was + first, text + first, (size_t)(last - first));
  memcpy(was_look + first, look + first, (size_t)(last - first) * sizeof *look);
  /* In some sizes letters reach a point into the next cell, or into the margin: those beside the change are drawn
     again too, and what they have in the cells after them stays as it is. */
  SetRect(&box, (short)(MARGIN + --first * width), y, (short)(MARGIN + ++last * width), (short)(y + height));
  if (first < 0) {
    first = 0;
    SetRect(&box, MARGIN - 2, y, box.right, box.bottom);
    SetRect(&edge, MARGIN - 2, y, MARGIN, box.bottom);
    EraseRect(&edge);
  }
  if (last > s->cols) {
    last = s->cols;
    box.right = (short)(MARGIN + last * width + 2);
    SetRect(&edge, (short)(box.right - 2), y, box.right, box.bottom);
    EraseRect(&edge);
  }
  ClipRect(&box);
  for (c = first; c < last;) {
    int start = c, l = look[c];
    RGBColor ink = l & COLOR ? colors[l & 15] : black, paper = l & BACK ? papers[l >> 8 & 15] : white;
    while (c < last && look[c] == l)
      c++;
    RGBForeColor(l & INVERSE ? &paper : &ink);
    RGBBackColor(l & INVERSE ? &ink : &paper);
    TextMode(srcCopy);          /* with the background: no flicker */
    MoveTo((short)(MARGIN + start * width), (short)(y + ascent));
    DrawText((Ptr)text, (short)start, (short)(c - start));
    if (leading) {              /* the letters' background does not reach to the next row */
      Rect gap;
      SetRect(&gap, (short)(MARGIN + start * width), (short)(y + height - leading), (short)(MARGIN + c * width), (short)(y + height));
      EraseRect(&gap);
    }
    if (l & BOLD) {             /* a second time, a point to the right: the width stays */
      TextMode(srcOr);
      MoveTo((short)(MARGIN + start * width + 1), (short)(y + ascent));
      DrawText((Ptr)text, (short)start, (short)(c - start));
    }
    if (l & FRAME) {
      SetRect(&box, (short)(MARGIN + start * width), y, (short)(MARGIN + c * width), (short)(y + height));
      RGBForeColor(&black);
      FrameRect(&box);
    }
  }
  RGBForeColor(&black);
  RGBBackColor(&white);
  ClipRect(&((WindowPtr)&s->record)->portRect);
}

static void draw(struct session *s) {
  int v;
  SetPort((WindowPtr)&s->record);
  if (!s->alt && s->bar && (GetControlMaximum(s->bar) != s->old.count || GetControlValue(s->bar) != s->old.count - s->back)) {
    SetControlMaximum(s->bar, (short)s->old.count);
    SetControlValue(s->bar, (short)(s->old.count - s->back));
  }
  for (v = 0; v < s->rows; v++)
    if (s->dirty[v]) {
      s->dirty[v] = 0;
      draw_row(s, v);
    }
}

static void all_dirty(struct session *s) {
  memset(s->dirty, 1, sizeof s->dirty);
}

/* The window is blank now. */
static void unknown(struct session *s) {
  memset(s->was_look, 0xFF, (size_t)(s->rows * s->cols) * sizeof *s->was_look);
  all_dirty(s);
}

/* Shows the rows that are n above the last ones. */
static void look_back(struct session *s, long n) {
  if (n > s->old.count)
    n = s->old.count;
  if (n < 0 || s->alt)
    n = 0;
  if (n != s->back) {
    s->back = n;
    all_dirty(s);
  }
}

/* ---- the screen that the programs write to ---- */

static void deselect(struct session *s) {
  if (s->from != s->to)
    all_dirty(s);
  s->from = s->to = 0;
}

/* The cells from to to - 1 of the screen change: what is selected stays so while its own text does. */
static void touch(struct session *s, int from, int to) {
  long base = s->pushed * s->cols;
  if (base + from < s->to && base + to > s->from)
    deselect(s);
}

static void blank(struct session *s, int from, int to) {
  int r, cols = s->cols;
  if (from >= to)
    return;
  touch(s, from, to);
  memset(s->text + from, ' ', (size_t)(to - from));
  memset(s->look + from, 0, (size_t)(to - from) * sizeof *s->look);
  for (r = from / cols; r * cols < to; r++) {
    mark(s, r);
    if ((r + 1) * cols <= to)
      s->wrapped[r] = 0;
  }
}

/* Moves the rows top to bottom - 1 up by n, or down when n is less than 0. What leaves the whole screen at its top is
   kept, unless a full-screen program has it. */
static void scroll(struct session *s, int top, int bottom, int n) {
  int rows = bottom - top, k = n < 0 ? -n : n, cols = s->cols, r;
  if (k > rows)
    k = rows;
  if (n > 0 && !top && bottom == s->rows && !s->alt) {
    for (r = 0; r < k; r++)
      push(&s->old, TEXT(s, r), LOOK(s, r), cols, s->wrapped[r]);
    s->pushed += k;             /* the selection's rows keep their numbers */
    if (s->from != s->to && s->from < (s->pushed - s->old.count) * cols)
      deselect(s);
    if (s->back)                /* the user reads there: that stays in its place */
      look_back(s, s->back + k);
  } else if (s->from != s->to) {        /* the selection moves with its text, if all of it stays */
    long base = s->pushed * cols, least = base + (n < 0 ? top : top + k) * cols, most = base + (n < 0 ? bottom - k : bottom) * cols;
    long by = (n < 0 ? k : -k) * cols;
    if (s->from >= least && s->to <= most) {
      s->from += by;
      s->to += by;
    } else {
      touch(s, top * cols, bottom * cols);
    }
  }
  if (rows > k) {
    int to = n < 0 ? top + k : top, from = n < 0 ? top : top + k;
    memmove(TEXT(s, to), TEXT(s, from), (size_t)((rows - k) * cols));
    memmove(LOOK(s, to), LOOK(s, from), (size_t)((rows - k) * cols) * sizeof *s->look);
    memmove(&s->wrapped[to], &s->wrapped[from], (size_t)(rows - k));
  }
  if (n < 0)
    blank(s, top * cols, (top + k) * cols);
  else
    blank(s, (bottom - k) * cols, bottom * cols);
  for (r = top; r < bottom; r++)
    mark(s, r);
}

/* ---- another size, and full-screen programs ---- */

/* Puts the screen's rows at the end of old, up to the last one in use. */
static void stow(struct session *s) {
  int last = s->rows * s->cols, r;
  while (last && s->text[last - 1] == ' ' && !s->look[last - 1])
    last--;
  last = last ? (last - 1) / s->cols : 0;
  if (last < s->row)
    last = s->row;
  for (r = 0; r <= last; r++)
    push(&s->old, TEXT(s, r), LOOK(s, r), s->cols, s->wrapped[r]);
  s->pushed += last + 1;
  s->kept = last + 1;
  s->below = last - s->row;
}

/* And back: what stow put there, and more of old when the screen was full. The screen is blank. */
static void unstow(struct session *s, int fill) {
  long n = fill && s->old.count > s->kept ? s->old.count : s->kept;
  int r;
  if (n > s->old.count)
    n = s->old.count;
  while (s->below >= s->rows && s->old.count) { /* the cursor comes before what follows it */
    pop(&s->old);
    s->pushed--;
    s->below--;
    n--;
  }
  if (n > s->rows)
    n = s->rows;
  for (r = 0; r < n; r++) {
    int wrapped;
    fetch(&s->old, s->old.count - n + r, TEXT(s, r), LOOK(s, r), s->cols, &wrapped);
    s->wrapped[r] = (char)wrapped;
  }
  for (r = 0; r < n; r++)
    pop(&s->old);
  s->pushed -= n;
  s->row = (int)n - 1 - s->below;
  if (s->row < 0)
    s->row = 0;
}

/* Wraps the lines of old anew for cols columns. The cursor is in column s->col of its row. */
static void rewrap(struct session *s, int cols) {
  static char text[MOST_COLS], row[MOST_COLS];
  static unsigned short look[MOST_COLS], row_look[MOST_COLS];
  struct history to;
  long i, made = 0, cursor = s->old.count - 1 - s->below, first = s->old.count - s->kept, cursor_at = 0, first_at = 0;
  int have = 0, column = s->col < s->cols ? s->col : s->cols - 1;
  to.data = malloc(HISTORY);
  if (!to.data)
    return;                     /* the rows are cut, or end early */
  forget(&to);
  for (i = 0; i < s->old.count; i++) {
    int wrapped, len = fetch(&s->old, i, text, look, s->cols, &wrapped), c;
    if (len > s->cols)
      len = s->cols;
    if (i == cursor && len <= column)
      len = column + 1;         /* the cursor may stand after the text */
    if (i == first)
      first_at = made;
    for (c = 0; c < len; c++) {
      if (have == cols) {
        push(&to, row, row_look, cols, 1);
        made++;
        have = 0;
      }
      if (i == cursor && c == column) {
        cursor_at = made;
        s->col = have;
      }
      row[have] = text[c];
      row_look[have++] = look[c];
    }
    if (!wrapped || i == s->old.count - 1) {
      push(&to, row, row_look, have, 0);
      made++;
      have = 0;
    }
  }
  free(s->old.data);
  s->old = to;
  s->pushed += made - i;
  s->kept = (int)(made - first_at);
  s->below = (int)(made - 1 - cursor_at);
}

/* Memory for the screen and for what the window shows of it */
static int room_for(struct session *s, int cols, int rows) {
  size_t n = (size_t)(cols * rows);
  char *block = malloc(n * 6);
  if (!block)
    return 0;
  free(s->look);
  s->look = (unsigned short *)block;
  s->was_look = s->look + n;
  s->text = block + n * 4;
  s->was = s->text + n;
  s->cols = cols;
  s->rows = rows;
  return 1;
}

static void type(struct session *s, const char *text, size_t n);

/* The window has another size now. */
static void resize(struct session *s, int cols, int rows) {
  int alt = s->alt, full, before = s->cols, r, c, ok;
  struct winsize size;
  if (cols == s->cols && rows == s->rows)
    return;
  deselect(s);
  look_back(s, 0);
  if (alt) {                    /* the program draws its screen anew: a part of it stays until then */
    char *text = s->text;
    unsigned short *look = s->look;
    int old_rows = s->rows, col = s->col;
    s->look = NULL;
    ok = room_for(s, cols, rows);
    if (ok) {
      memset(s->text, ' ', (size_t)(cols * rows));
      memset(s->look, 0, (size_t)(cols * rows) * sizeof *s->look);
      for (r = 0; r < rows && r < old_rows; r++)
        for (c = 0; c < cols && c < before; c++) {
          TEXT(s, r)[c] = text[r * before + c];
          LOOK(s, r)[c] = look[r * before + c];
        }
      free(look);
      if (cols != before) {     /* and the shell's lines, whose cursor is in main_col */
        s->cols = before;
        s->col = s->main_col;
        rewrap(s, cols);
        s->main_col = s->col;
        s->cols = cols;
      }
      s->col = within(col, cols);
      s->row = within(s->row, rows);
      s->saved_row = within(s->saved_row, rows);
      s->saved_col = within(s->saved_col, cols);
    } else {
      s->look = look;
    }
  } else {
    void *room = malloc((size_t)(cols * rows) * 6);     /* first, whether there is any */
    ok = room != NULL;
    free(room);
    if (!ok) {
      SysBeep(1);
      return;
    }
    stow(s);
    full = s->kept >= s->rows;
    if (cols != before)
      rewrap(s, cols);
    room_for(s, cols, rows);
    memset(s->text, ' ', (size_t)(s->cols * s->rows));
    memset(s->look, 0, (size_t)(s->cols * s->rows) * sizeof *s->look);
    memset(s->wrapped, 0, sizeof s->wrapped);
    unstow(s, full);
    s->saved_row = s->saved_col = 0;
  }
  s->top = 0;
  s->bottom = s->rows;
  unknown(s);
  if (!ok) {
    SysBeep(1);
    return;
  }
  memset(&size, 0, sizeof size);
  size.ws_row = (unsigned short)rows;
  size.ws_col = (unsigned short)cols;
  if (s->master >= 0)
    ioctl(s->master, TIOCSWINSZ, &size);        /* its programs get SIGWINCH */
}

/* A full-screen program begins or ends: the shell's screen waits at the end of old. */
static void full_screen(struct session *s, int on) {
  if (on == s->alt) {
    if (on)
      blank(s, 0, s->rows * s->cols);
    return;
  }
  deselect(s);
  look_back(s, 0);
  if (on) {
    stow(s);
    s->main_col = s->col;
    s->alt = 1;
    blank(s, 0, s->rows * s->cols);
  } else {
    blank(s, 0, s->rows * s->cols);
    s->alt = 0;
    unstow(s, 0);
    s->col = s->main_col;
    s->top = 0;
    s->bottom = s->rows;
    s->attr = 0;
  }
  all_dirty(s);
  if (s->bar)
    HiliteControl(s->bar, on || !s->active ? 255 : 0);
}

static void line_feed(struct session *s) {
  if (s->row == s->bottom - 1)
    scroll(s, s->top, s->bottom, 1);
  else if (s->row < s->rows - 1)
    s->row++;
}

static void put(struct session *s, char c) {
  if (s->col >= s->cols && s->nowrap) {
    s->col = s->cols - 1;          /* the rest of the line takes turns in the last column */
  } else if (s->col >= s->cols) {
    s->wrapped[s->row] = 1;
    s->col = 0;
    line_feed(s);
  }
  touch(s, s->row * s->cols + s->col, s->row * s->cols + s->col + 1);
  TEXT(s, s->row)[s->col] = c;
  LOOK(s, s->row)[s->col++] = (unsigned short)s->attr;
}

static void put_unicode(struct session *s, unsigned long u) {
  int i;
  if (u < 0x80) {
    put(s, (char)u);
    return;
  }
  for (i = 0; i < 128; i++)
    if (roman_hi[i] == u) {
      put(s, (char)(0x80 + i));
      return;
    }
  /* What tools draw with, and MacRoman lacks */
  put(s, u >= 0x2500 && u < 0x2580 ? (u == 0x2502 || u == 0x2503 ? '|' : u < 0x2504 ? '-' : '+')
         : u == 0x2714 || u == 0x2713 ? (char)0xC3 : '?');
}

static void reset(struct session *s) {
  if (s->alt)
    full_screen(s, 0);
  s->row = s->col = s->attr = s->top = s->hidden = s->esc = s->u8need = 0;
  s->saved_row = s->saved_col = s->saved_attr = s->nowrap = 0;
  s->bottom = s->rows;
  blank(s, 0, s->rows * s->cols);
}

/* SGR: colors and the like */
static void looks(struct session *s) {
  int i;
  for (i = 0; i <= s->params; i++) {
    int p = s->param[i];
    if (p == 0) s->attr = 0;
    else if (p == 1) s->attr |= BOLD;
    else if (p == 7) s->attr |= INVERSE;
    else if (p == 22) s->attr &= ~BOLD;
    else if (p == 27) s->attr &= ~INVERSE;
    else if (p >= 30 && p < 38) s->attr = (s->attr & ~15) | COLOR | (p - 30);
    else if (p >= 90 && p < 98) s->attr = (s->attr & ~15) | COLOR | (p - 90 + 8);
    else if (p == 39) s->attr &= ~(COLOR | 15);
    else if (p >= 40 && p < 48) s->attr = (s->attr & ~BEHIND) | BACK | (p - 40) << 8;
    else if (p >= 100 && p < 108) s->attr = (s->attr & ~BEHIND) | BACK | (p - 100 + 8) << 8;
    else if (p == 49) s->attr &= ~(BACK | BEHIND);
    else if (p == 38 || p == 48) {      /* of 256 colors the first 16; the others are left out */
      if (i + 2 <= s->params && s->param[i + 1] == 5) {
        if (p == 38 && s->param[i + 2] < 16)
          s->attr = (s->attr & ~15) | COLOR | s->param[i + 2];
        else if (p == 48 && s->param[i + 2] < 16)
          s->attr = (s->attr & ~BEHIND) | BACK | s->param[i + 2] << 8;
        i += 2;
      } else {
        i += 4;
      }
    }
  }
}

static void control(struct session *s, char c) {
  int a = s->param[0] ? s->param[0] : 1, at, end = (s->row + 1) * s->cols, i;
  if (s->private) {
    if (s->private == '?' && (c == 'h' || c == 'l')) {
      if (s->param[0] == 25)
        s->hidden = c == 'l';
      else if (s->param[0] == 7)
        s->nowrap = c == 'l';
      else if (s->param[0] == 1049 || s->param[0] == 1047 || s->param[0] == 47)
        full_screen(s, c == 'h');
    }
    return;
  }
  if (s->col >= s->cols && c != 'm' && c != 'n')
    s->col = s->cols - 1;
  at = s->row * s->cols + s->col;
  switch (c) {
  case 'A': s->row = within(s->row - a, s->rows); break;
  case 'B': case 'e': s->row = within(s->row + a, s->rows); break;
  case 'C': case 'a': s->col = within(s->col + a, s->cols); break;
  case 'D': s->col = within(s->col - a, s->cols); break;
  case 'E': s->row = within(s->row + a, s->rows); s->col = 0; break;
  case 'F': s->row = within(s->row - a, s->rows); s->col = 0; break;
  case 'G': case '`': s->col = within(a - 1, s->cols); break;
  case 'd': s->row = within(a - 1, s->rows); break;
  case 'H': case 'f':
    s->row = within(a - 1, s->rows);
    s->col = within(s->param[1] - 1, s->cols);
    break;
  case 'J':
    if (s->param[0] < 3)
      blank(s, s->param[0] ? 0 : at, s->param[0] == 1 ? at + 1 : s->rows * s->cols);
    else if (s->param[0] == 3 && !s->alt) {
      look_back(s, 0);
      deselect(s);
      forget(&s->old);
    }
    break;
  case 'K':
    if (s->param[0] < 3)
      blank(s, s->param[0] ? s->row * s->cols : at, s->param[0] == 1 ? at + 1 : end);
    break;
  case 'X': blank(s, at, at + a < end ? at + a : end); break;
  case 'P': case '@':
    touch(s, s->row * s->cols + s->col, (s->row + 1) * s->cols);
    if (a > s->cols - s->col)
      a = s->cols - s->col;
    i = s->cols - s->col - a;
    if (c == 'P') {
      memmove(&TEXT(s, s->row)[s->col], &TEXT(s, s->row)[s->col + a], (size_t)i);
      memmove(&LOOK(s, s->row)[s->col], &LOOK(s, s->row)[s->col + a], (size_t)i * sizeof *s->look);
      blank(s, end - a, end);
    } else {
      memmove(&TEXT(s, s->row)[s->col + a], &TEXT(s, s->row)[s->col], (size_t)i);
      memmove(&LOOK(s, s->row)[s->col + a], &LOOK(s, s->row)[s->col], (size_t)i * sizeof *s->look);
      blank(s, at, at + a);
    }
    break;
  case 'L': case 'M':
    if (s->row >= s->top && s->row < s->bottom)
      scroll(s, s->row, s->bottom, c == 'M' ? a : -a);
    break;
  case 'S': scroll(s, s->top, s->bottom, a); break;
  case 'T': scroll(s, s->top, s->bottom, -a); break;
  case 'm': looks(s); break;
  case 'r':
    s->top = within(a - 1, s->rows);
    s->bottom = s->param[1] ? within(s->param[1] - 1, s->rows) + 1 : s->rows;
    if (s->bottom - s->top < 2) {
      s->top = 0;
      s->bottom = s->rows;
    }
    s->row = s->col = 0;
    break;
  case 's': s->saved_row = s->row; s->saved_col = s->col; break;
  case 'u': s->row = s->saved_row; s->col = s->saved_col; break;
  case 'n': {
    char answer[24];
    if (s->param[0] == 6)
      type(s, answer, (size_t)sprintf(answer, "\033[%d;%dR", s->row + 1, (s->col < s->cols ? s->col : s->cols - 1) + 1));
    else if (s->param[0] == 5)
      type(s, "\033[0n", 4);
    break;
  }
  case 'c': type(s, "\033[?1;0c", 7); break;
  }
}

static void set_title(struct session *s) {
  Str255 name;
  char *t = s->title;
  if (s->titled < 2 || (t[0] != '0' && t[0] != '2') || t[1] != ';')
    return;                     /* another string: not a title */
  name[0] = (unsigned char)mac_text(t + 2, (size_t)s->titled - 2, name + 1, 255);
  SetWTitle((WindowPtr)&s->record, name);
}

/* The next character of an escape sequence */
static void escape(struct session *s, unsigned char c) {
  switch (s->esc) {
  case 1:
    s->esc = 0;
    switch (c) {
    case '[':
      s->esc = 2;
      s->params = s->private = 0;
      memset(s->param, 0, sizeof s->param);
      break;
    case ']': s->esc = 3; s->titled = 0; break;
    case 'P': case '_': case '^': s->esc = 3; s->titled = -1; break;
    case '(': case ')': case '#': s->esc = 5; break;
    case '7': s->saved_row = s->row; s->saved_col = s->col; s->saved_attr = s->attr; break;
    case '8': s->row = s->saved_row; s->col = s->saved_col; s->attr = s->saved_attr; break;
    case 'D': line_feed(s); break;
    case 'E': s->col = 0; line_feed(s); break;
    case 'M':
      if (s->row == s->top)
        scroll(s, s->top, s->bottom, -1);
      else if (s->row)
        s->row--;
      break;
    case 'c': reset(s); break;
    }
    break;
  case 2:
    if (c >= '0' && c <= '9') {
      if (s->param[s->params] < 10000)
        s->param[s->params] = s->param[s->params] * 10 + (c - '0');
    } else if (c == ';' || c == ':') {
      if (s->params < 7)
        s->params++;
    } else if (c >= '<' && c <= '?') {
      s->private = c;
    } else if (c < '@') {
      s->private = 1;           /* a sequence of a kind that is not known here */
    } else {
      s->esc = 0;
      control(s, (char)c);
    }
    break;
  case 3:                       /* a string: up to BEL, or ESC and a backslash */
    if (c == 7 || c == 27) {
      if (s->titled >= 0)
        set_title(s);
      s->esc = c == 7 ? 0 : 5;
    } else if (s->titled >= 0 && s->titled < (int)sizeof s->title) {
      s->title[s->titled++] = (char)c;
    }
    break;
  default: s->esc = 0;
  }
}

static void output(struct session *s, const unsigned char *p, size_t n) {
  mark(s, s->row);
  for (; n; p++, n--) {
    unsigned char c = *p;
    int row = s->row;
    if (s->u8need && (c & 0xC0) != 0x80) {
      s->u8need = 0;
      put(s, '?');
    }
    if (s->u8need) {
      s->u8[s->u8have++] = c;
      if (s->u8have == s->u8need) {
        unsigned long u = s->u8need == 2 ? s->u8[0] & 0x1F : s->u8need == 3 ? s->u8[0] & 0x0F : s->u8[0] & 0x07;
        int i;
        for (i = 1; i < s->u8need; i++)
          u = u << 6 | (s->u8[i] & 0x3F);
        s->u8need = 0;
        put_unicode(s, u);
      }
    } else if (s->esc) {
      escape(s, c);
    } else if (c >= 0xC2 && c < 0xF5) {
      s->u8[0] = c;
      s->u8have = 1;
      s->u8need = c < 0xE0 ? 2 : c < 0xF0 ? 3 : 4;
    } else if (c >= 32 && c != 127) {
      put(s, c < 0x80 ? (char)c : '?');
    } else {
      switch (c) {
      case 27: s->esc = 1; break;
      case '\n': case 11: case 12: line_feed(s); break;
      case '\r': s->col = 0; break;
      case '\b':
        if (s->col >= s->cols)
          s->col = s->cols - 1;
        if (s->col)
          s->col--;
        break;
      case '\t': s->col = within((s->col / 8 + 1) * 8, s->cols); break;
      case 7: SysBeep(1); break;
      }
    }
    mark(s, row);
    mark(s, s->row);
  }
}

static void say(struct session *s, const char *text) {
  output(s, (const unsigned char *)text, strlen(text));
}

/* ---- sessions ---- */

static int alert(AlertType kind, StringPtr title, const char *text, StringPtr action);

/* Starts bash in a session, or the editor with the file at path when that is not NULL. The text files that are made in
   a session belong to this program (MAC_CREATOR): the Finder opens them here (on_documents). */
static int start_shell(struct session *s, const char *path) {
  static char edit[] = "cd \"${1%/*}/\"; [ -z \"$EDITOR\" ] || exec \"$EDITOR\" \"$1\"; "
                       "echo 'There is no editor here. Open Install MacBash, and check nano or vi.'; read -r";
  char var[4][1200];
  char *args[] = {"bash", "--login", "--no-config", path ? "-c" : "-i", path ? edit : NULL, "edit", (char *)path, NULL};
  char *env[] = {var[0], var[1], var[2], "PATH=/usr/bin", "TMPDIR=/tmp", "TERM=xterm", "TERM_PROGRAM=Terminal",
                 "LANG=C.UTF-8", "MAC_CREATOR=bTrm", getenv("UNIX_ROOT") ? var[3] : NULL, NULL};
  struct passwd *user = getpwuid(getuid());
  const char *home = user ? user->pw_dir : "/";
  posix_spawn_file_actions_t a;
  struct winsize size;
  int slave, err, i;
  memset(&size, 0, sizeof size);
  size.ws_row = (unsigned short)s->rows;
  size.ws_col = (unsigned short)s->cols;
  mkdir(home, 0777);                    /* /etc/profile puts the first files there */
  snprintf(var[0], sizeof var[0], "HOME=%s", home);
  snprintf(var[1], sizeof var[1], "USER=%s", user ? user->pw_name : "mac");
  snprintf(var[2], sizeof var[2], "PWD=%s", home);
  if (getenv("UNIX_ROOT"))
    snprintf(var[3], sizeof var[3], "UNIX_ROOT=%s", getenv("UNIX_ROOT"));
  if (openpty(&s->master, &slave, NULL, NULL, &size) < 0)
    return errno;
  fcntl(s->master, F_SETFD, FD_CLOEXEC);
  fcntl(slave, F_SETFD, FD_CLOEXEC);
  fcntl(s->master, F_SETFL, fcntl(s->master, F_GETFL) | O_NONBLOCK);
  posix_spawn_file_actions_init(&a);
  for (i = 0; i < 3; i++)
    posix_spawn_file_actions_adddup2(&a, slave, i);
  chdir(home);
  err = posix_spawn(&s->pid, "/usr/bin/bash", &a, NULL, args, env);
  posix_spawn_file_actions_destroy(&a);
  close(slave);
  if (err) {
    close(s->master);
    s->master = -1;
  }
  return err;
}

/* The place of the scroll bar, which shares its lines with the window's frame */
static void place_bar(struct session *s) {
  Rect *port = &((WindowPtr)&s->record)->portRect;
  MoveControl(s->bar, (short)(port->right - BAR), -1);
  SizeControl(s->bar, BAR + 1, (short)(port->bottom - port->top - 13));
  SetControlViewSize(s->bar, s->rows);
}

static short window_width(int cols) {
  return (short)(2 * MARGIN + cols * width + BAR);
}

static short window_height(int rows) {
  return (short)(2 * MARGIN + rows * height);
}

/* How many characters fit on the screen, in a window at its top left */
static void most(int *cols, int *rows) {
  Rect all = screen.screenBits.bounds;
  *cols = (all.right - all.left - 14 - window_width(0)) / width;
  *rows = (all.bottom - all.top - LMGetMBarHeight() - 32 - window_height(0)) / height;
  *cols = *cols < LEAST_COLS ? LEAST_COLS : *cols > MOST_COLS ? MOST_COLS : *cols;
  *rows = *rows < LEAST_ROWS ? LEAST_ROWS : *rows > MOST_ROWS ? MOST_ROWS : *rows;
}

/* The box in the corner, without the line that DrawGrowIcon has for a second scroll bar */
static void draw_corner(struct session *s) {
  WindowPtr w = (WindowPtr)&s->record;
  RgnHandle was = NewRgn();
  Rect r = w->portRect;
  r.left = (short)(r.right - BAR);
  r.top = (short)(r.bottom - BAR);
  GetClip(was);
  ClipRect(&r);
  DrawGrowIcon(w);
  SetClip(was);
  DisposeRgn(was);
}

/* Where a window of so many points begins, at at if its end is on the screen then, but not before least */
static int on_screen(int at, int points, int end, int least) {
  if (at + points > end - 7)
    at = end - 7 - points;
  return at < least ? least : at;
}

/* Opens a window with bash, or with the file at path in the editor. */
static void open_session(const char *path) {
  static int count;
  struct session *s = NULL;
  Rect bounds;
  Str255 title;
  char text[200];
  int i, err, step, cols, rows, left, top;
  for (i = 0; i < SESSIONS && !s; i++)
    if (!sessions[i].used)
      s = &sessions[i];
  if (!s) {
    SysBeep(1);
    return;
  }
  memset(s, 0, sizeof *s);
  step = count++ % 8 * 20;
  most(&cols, &rows);
  cols = cols < COLS ? cols : COLS;
  rows = rows < ROWS ? rows : ROWS;
  s->want_cols = COLS;
  s->want_rows = ROWS;
  if (!room_for(s, cols, rows) || !(s->old.data = malloc(HISTORY))) {
    free(s->look);
    alert(kAlertStopAlert, "\pThere is not enough memory for another window.", "Close a window, or quit a program.", NULL);
    return;
  }
  forget(&s->old);
  left = on_screen(8 + step, window_width(cols), screen.screenBits.bounds.right, 7);
  top = on_screen(44 + step, window_height(rows), screen.screenBits.bounds.bottom, LMGetMBarHeight() + 24);
  SetRect(&bounds, (short)left, (short)top, (short)(left + window_width(cols)), (short)(top + window_height(rows)));
  if (path)                     /* the programs' titles come in UTF-8 too: see set_title */
    title[0] = (unsigned char)mac_text(strrchr(path, '/') + 1, strlen(strrchr(path, '/') + 1), title + 1, 63);
  else
    title[0] = (unsigned char)sprintf((char *)title + 1, "bash %d", count);
  if (title[0] > 63)
    title[0] = 63;
  NewCWindow(&s->record, &bounds, title, false, 8 /* zoomDocProc */, (WindowPtr)-1, true, 0);
  s->used = 1;
  s->began = TickCount();
  s->master = -1;
  reset(s);
  unknown(s);
  SetPort((WindowPtr)&s->record);
  TextFont(kFontIDMonaco);
  TextSize((short)size_now);
  s->bar = NewControl((WindowPtr)&s->record, &bounds, "\p", false, 0, 0, 0, kControlScrollBarLiveProc, (long)s);
  if (s->bar) {
    place_bar(s);
    ShowControl(s->bar);
  }
  ShowWindow((WindowPtr)&s->record);
  err = start_shell(s, path);
  if (err) {
    snprintf(text, sizeof text, "Can't start bash: %s\r\n\r\n%s", strerror(err),
             err == ENOENT   ? "The folder Unix is missing. Open Install MacBash on its disk."
             : err == ENOMEM ? "There is not enough memory. Close another session or quit a program."
                             : "Close this window, and try File > New again.");
    say(s, text);
  }
}

static void new_session(void) { open_session(NULL); }

static void remember(pid_t pid) {
  int i;
  for (i = 0; i < NOTES; i++)
    if (!ended[i]) {
      ended[i] = pid;
      return;
    }
}

/* The window goes at once. What ran in it gets SIGHUP, and is waited for later. */
static void close_session(struct session *s) {
  if (paste_to == s) {
    free(paste);
    paste = NULL;
    paste_to = NULL;
  }
  if (s->master >= 0) {
    close(s->master);
    if (s->pid)
      remember(s->pid);
  }
  CloseWindow((WindowPtr)&s->record);     /* and its scroll bar */
  free(s->look);
  free(s->old.data);
  s->used = 0;
}

static void type(struct session *s, const char *text, size_t n) {
  if (s->master >= 0 && write(s->master, text, n) < 0 && errno == EAGAIN)
    SysBeep(1);
}

/* Lets the sessions run on: their output, their ends, and what is being pasted. Tells if something happened. */
static int serve(void) {
  static unsigned long next;
  int i, busy = 0, look = TickCount() >= next;
  if (look)
    next = TickCount() + 10;
  for (i = 0; i < SESSIONS; i++) {
    struct session *s = &sessions[i];
    unsigned char buf[2048];
    long n;
    int status, k, over = 0;
    if (!s->used)
      continue;
    if (s->master >= 0) {
      /* The status first: what the program wrote before its end is then in the terminal. */
      over = look && waitpid(s->pid, &status, WNOHANG) == s->pid;
      for (k = 0; (k < 4 || over) && (n = read(s->master, buf, sizeof buf)) > 0; k++) {
        output(s, buf, (size_t)n);
        busy = 1;
      }
    }
    if (over) {
      s->pid = 0;
      /* A shell that fails at once leaves its message to read. */
      if (WIFEXITED(status) && (WEXITSTATUS(status) == 0 || TickCount() - s->began > 5 * 60)) {
        close_session(s);
        continue;
      }
      say(s, "\r\n[bash has ended]");
      close(s->master);
      s->master = -1;
      mark(s, s->row);
    }
    draw(s);
  }
  if (paste) {
    long n = write(paste_to->master, paste + paste_at, paste_size - paste_at);
    if (n > 0) {
      paste_at += (size_t)n;
      busy = 1;
    }
    if (paste_at == paste_size || (n < 0 && errno != EAGAIN)) {
      free(paste);
      paste = NULL;
      paste_to = NULL;
    }
  }
  for (i = 0; look && i < NOTES; i++)
    if (ended[i] && waitpid(ended[i], NULL, WNOHANG) != 0)
      ended[i] = 0;
  return busy;
}

/* ---- the Edit menu ---- */

static void copy(struct session *s) {
  long cols = s->cols, first = s->from / cols, last = (s->to - 1) / cols, n = 0, k;
  char *text;
  if (s->from == s->to)
    return;
  text = malloc((size_t)((last - first + 1) * (cols + 1)));
  if (!text) {
    SysBeep(1);
    return;
  }
  for (k = first; k <= last; k++) {
    static char row[MOST_COLS];
    static unsigned short look[MOST_COLS];
    long a = k == first ? s->from - k * cols : 0, b = k == last ? s->to - k * cols : cols, line = n;
    int wrapped;
    if (k < s->pushed) {
      fetch(&s->old, s->old.count - s->pushed + k, row, look, (int)cols, &wrapped);
    } else {
      memcpy(row, TEXT(s, k - s->pushed), (size_t)cols);
      wrapped = s->wrapped[k - s->pushed];
    }
    memcpy(text + n, row + a, (size_t)(b - a));
    n += b - a;
    if (k < last && !wrapped) {
      while (n > line && text[n - 1] == ' ')
        n--;
      text[n++] = '\r';
    }
  }
  while (n && (text[n - 1] == ' ' || text[n - 1] == '\r'))
    n--;
  ZeroScrap();
  if (PutScrap(n, 'TEXT', text) != noErr)
    SysBeep(1);
  free(text);
}

/* A MacRoman character as UTF-8: gives its length. */
static int utf8(unsigned char c, char *out) {
  unsigned u = c < 0x80 ? c : roman_hi[c - 0x80];
  if (u < 0x80)
    return out[0] = (char)u, 1;
  if (u < 0x800)
    return out[0] = (char)(0xC0 | u >> 6), out[1] = (char)(0x80 | (u & 0x3F)), 2;
  out[0] = (char)(0xE0 | u >> 12);
  out[1] = (char)(0x80 | (u >> 6 & 0x3F));
  out[2] = (char)(0x80 | (u & 0x3F));
  return 3;
}

static void paste_into(struct session *s) {
  Handle h;
  SInt32 offset;
  long n, i;
  if (paste || s->master < 0 || !(h = NewHandle(0)))
    return;
  n = GetScrap(h, 'TEXT', &offset);
  if (n > 0 && (paste = malloc((size_t)n * 3)) != NULL) {
    for (paste_size = 0, i = 0; i < n; i++) {
      unsigned char c = (unsigned char)(*h)[i];
      if (c == '\n')
        c = '\r';               /* the Return key */
      if (c >= 32 || c == '\r' || c == '\t')
        paste_size += (size_t)utf8(c, paste + paste_size);
    }
    paste_at = 0;
    paste_to = s;
  } else if (n > 0) {
    SysBeep(1);
  }
  DisposeHandle(h);
}

/* ---- the SSH menu: the server that starts with the Mac (sshd/src/install.rs), and the user's keys ---- */

#define SERVER "/usr/lib/macbash/sshd"
#define KEYGEN "/usr/bin/ssh-keygen"
static struct session *listed[SESSIONS];       /* the Window menu's items */

static const char *home(void) {
  struct passwd *user = getpwuid(getuid());
  return user ? user->pw_dir : "/";
}

static const char *public_key(void) {
  static char path[1200];
  snprintf(path, sizeof path, "%s/.ssh/id_ed25519.pub", home());
  return path;
}

static int in_folder(OSType folder, ConstStr255Param name) {
  FSSpec file;
  short volume;
  long id;
  return FindFolder(kOnSystemDisk, folder, kDontCreateFolder, &volume, &id) == noErr &&
         FSMakeFSSpec(volume, id, name, &file) == noErr;
}

/* 1: on, 0: off, -1: not installed */
static int server_state(void) {
  return in_folder('extn', "\pSSH Server") ? 1 : in_folder('extD', "\pSSH Server") ? 0 : -1;
}

/* Whether another user of Multiple Users than the owner of the Mac is logged in. The server is the owner's. */
static int other_user(void) {
  short volume;
  long id;
  return FindFolder(kOnSystemDisk, 'cusr', kDontCreateFolder, &volume, &id) == noErr;
}

static unsigned char copy_it[] = "\pCopy Public";       /* a button of alerts about something done: the other is Done */

/* An alert. Text is cut to 255 characters, with returns at the ends of its lines. action is the default button; with
   it there is Cancel too. Tells if it was action. */
static int alert(AlertType kind, StringPtr title, const char *text, StringPtr action) {
  AlertStdAlertParamRec how;
  Str255 more;
  short hit = 0;
  size_t n = strlen(text), i;
  while (n && text[n - 1] == '\n')
    n--;
  more[0] = (unsigned char)mac_text(text, n, more + 1, 255);
  for (i = 1; i <= more[0]; i++)
    if (more[i] == '\n')
      more[i] = '\r';
  memset(&how, 0, sizeof how);
  how.movable = false;
  how.defaultText = action ? action : (StringPtr)kAlertDefaultOKText;
  how.cancelText = action ? (action == copy_it ? (StringPtr)"\pDone" : (StringPtr)kAlertDefaultCancelText) : NULL;
  how.defaultButton = kAlertStdAlertOKButton;
  how.cancelButton = action ? kAlertStdAlertCancelButton : 0;
  how.position = kWindowDefaultPosition;
  InitCursor();
  StandardAlert(kind, title, more, &how, &hit);
  return hit == kAlertStdAlertOKButton;
}

/* Runs a program with the words args and the text input. Gives the last line that it wrote; NULL: it did not work, and an alert said so. */
static const char *run(const char *program, char *args[], const char *input, size_t size) {
  static char said[2048];
  posix_spawn_file_actions_t a;
  int ends[2], in[2] = {-1, -1}, err, status = 0;
  size_t have = 0;
  long n;
  pid_t pid;
  char root[1200], where[1200], *last;
  char *env[] = {"PATH=/usr/bin", "TMPDIR=/tmp", where, getenv("UNIX_ROOT") ? root : NULL, NULL};
  CursHandle watch = GetCursor(watchCursor);
  if (getenv("UNIX_ROOT"))
    snprintf(root, sizeof root, "UNIX_ROOT=%s", getenv("UNIX_ROOT"));
  snprintf(where, sizeof where, "HOME=%s", home());
  if (watch)
    SetCursor(*watch);
  if (pipe(ends) < 0 || (input && pipe(in) < 0)) {
    InitCursor();
    alert(kAlertStopAlert, "\pThere is not enough memory.", "", NULL);
    return NULL;
  }
  fcntl(ends[0], F_SETFD, FD_CLOEXEC);
  posix_spawn_file_actions_init(&a);
  if (input) {
    fcntl(in[1], F_SETFD, FD_CLOEXEC);
    posix_spawn_file_actions_adddup2(&a, in[0], 0);
    posix_spawn_file_actions_addclose(&a, in[0]);
  }
  posix_spawn_file_actions_adddup2(&a, ends[1], 1);
  posix_spawn_file_actions_adddup2(&a, ends[1], 2);
  posix_spawn_file_actions_addclose(&a, ends[1]);
  err = posix_spawn(&pid, program, &a, NULL, args, env);
  posix_spawn_file_actions_destroy(&a);
  close(ends[1]);
  if (input) {
    close(in[0]);
    while (!err && size && (n = write(in[1], input, size)) > 0) {
      input += n;
      size -= (size_t)n;
    }
    close(in[1]);
  }
  if (!err) {
    while ((n = read(ends[0], said + have, sizeof said - 1 - have)) > 0 || (n < 0 && errno == EINTR))
      if (n > 0 && (have += (size_t)n) > sizeof said / 2) {     /* the end is what counts */
        memmove(said, said + have - 512, 512);
        have = 512;
      }
    waitpid(pid, &status, 0);
  }
  close(ends[0]);
  InitCursor();
  while (have && said[have - 1] == '\n')
    have--;
  said[have] = 0;
  last = strrchr(said, '\n');
  last = last ? last + 1 : said;
  if (err)
    alert(kAlertStopAlert, "\pThe program does not start.", strerror(err), NULL);
  else if (status)
    alert(kAlertStopAlert, "\pThat did not work.", !strncmp(last, "sshd: ", 6) ? last + 6 : !strncmp(last, "ssh-keygen: ", 12) ? last + 12 : last, NULL);
  return err || status ? NULL : last;
}

static void copy_public_key(void) {
  char line[512];
  int f = open(public_key(), O_RDONLY);
  long n = f < 0 ? -1 : read(f, line, sizeof line);
  if (f >= 0)
    close(f);
  while (n > 0 && (line[n - 1] == '\n' || line[n - 1] == '\r'))
    n--;
  if (n <= 0) {
    alert(kAlertStopAlert, "\pThe public key can't be read.", public_key(), NULL);
    return;
  }
  ZeroScrap();
  PutScrap(n, 'TEXT', line);
}

static void event(EventRecord *ev);
static void adjust_menus(void);
static void enable(MenuHandle m, short item, int on);

/* ---- the window to paste keys into ---- */

enum { PUBLIC, PRIVATE, FIELDS };
enum { B_FILE, B_CANCEL, B_SAVE, BUTTONS };
static struct {
  WindowRecord record;
  int fields, at;                       /* 1: the public key only; and the field with the insertion point */
  Rect box[FIELDS];
  TEHandle text[FIELDS];
  ControlHandle button[BUTTONS];
  const char *about;
} form;
#define FORM ((WindowPtr)&form.record)

/* TextEdit draws on white, the rest of the window is gray. */
static void on_white(void) {
  SetPort(FORM);
  NormalizeThemeDrawingState();
  TextFont(kFontIDMonaco);
  TextSize(9);
}

static void on_gray(void) {
  SetPort(FORM);
  SetThemeWindowBackground(FORM, kThemeBrushDialogBackgroundActive, false);
}

static void draw_form(void) {
  static const char *const names[] = {"Public Key", "Private Key"};
  Rect r;
  int i;
  on_gray();
  EraseRect(&FORM->portRect);
  TextFont(kFontIDGeneva);
  TextSize(9);
  SetRect(&r, 12, 8, 458, 46);
  TETextBox((Ptr)form.about, (long)strlen(form.about), &r, 0);
  TextFont(0);
  TextSize(12);
  for (i = 0; i < form.fields; i++) {
    MoveTo(12, (short)(form.box[i].top - 7));
    DrawText((Ptr)names[i], 0, (short)strlen(names[i]));
    DrawThemeEditTextFrame(&form.box[i], kThemeStateActive);
    DrawThemeFocusRect(&form.box[i], i == form.at);
  }
  DrawControls(FORM);
  on_white();
  for (i = 0; i < form.fields; i++) {
    EraseRect(&form.box[i]);
    TEUpdate(&form.box[i], form.text[i]);
  }
  on_gray();
}

static void go_to(int field) {
  if (field == form.at)
    return;
  on_white();
  TEDeactivate(form.text[form.at]);
  form.at = field;
  TEActivate(form.text[field]);
  draw_form();
}

/* Pasted text may have the line ends of Unix. */
static void mend(int field) {
  TEHandle te = form.text[field];
  long i, n = (*te)->teLength, had = 0;
  char *c = *(*te)->hText;
  for (i = 0; i < n; i++)
    if (c[i] == '\n')
      c[i] = '\r', had = 1;
  if (had) {
    TECalText(te);
    EraseRect(&form.box[field]);
    TEUpdate(&form.box[field], te);
  }
}

static void form_edit(short item) {
  TEHandle te = form.text[form.at];
  on_white();
  if ((item == E_CUT || item == E_COPY) && (*te)->selStart != (*te)->selEnd) {
    ZeroScrap();
    if (item == E_CUT)
      TECut(te);
    else
      TECopy(te);
    TEToScrap();
  } else if (item == E_PASTE && TEFromScrap() == noErr) {
    TEPaste(te);
    mend(form.at);
  } else if (item == E_ALL) {
    TESetSelect(0, 32767, te);
  }
  on_gray();
}

/* The windows behind a file dialog are drawn as it moves. */
static pascal void behind(NavEventCallbackMessage what, NavCBRecPtr cb, void *data) {
  EventRecord *ev = cb->eventData.eventDataParms.event;
  (void)data;
  if (what != kNavCBEvent || ev->what != updateEvt)
    return;
  if ((WindowPtr)ev->message == FORM) {
    BeginUpdate(FORM);
    draw_form();
    EndUpdate(FORM);
  } else {
    event(ev);
  }
}

/* Reads a key from a file into its field. Files of every kind are shown: one from another computer has no type. */
static void from_file(void) {
  static char text[8192];
  NavDialogOptions how;
  NavReplyRecord reply;
  NavEventUPP events = NewNavEventUPP(behind);
  FSSpec file;
  AEKeyword word;
  DescType type;
  Size got;
  long n = sizeof text - 1, i, k;
  short f;
  int field;
  OSErr err = NavGetDefaultDialogOptions(&how);
  memcpy(how.windowTitle, "\pChoose a Key", 13);
  memcpy(how.actionButtonLabel, "\pOpen", 5);
  how.dialogOptionFlags = 7;   /* kNavNoTypePopup, kNavDontAutoTranslate, kNavDontAddTranslateItems: not in the SDK's header */
  memset(&reply, 0, sizeof reply);
  if (err == noErr)
    err = NavGetFile(NULL, &reply, &how, events, NULL, NULL, NULL, NULL);
  DisposeNavEventUPP(events);
  if (err == noErr && !reply.validRecord)
    err = userCanceledErr;
  if (err == noErr)
    err = AEGetNthPtr(&reply.selection, 1, typeFSS, &word, &type, &file, sizeof file, &got);
  if (reply.validRecord)
    NavDisposeReply(&reply);
  if (err == noErr && (err = FSpOpenDF(&file, fsRdPerm, &f)) == noErr) {
    err = FSRead(f, &n, text);
    FSClose(f);
    if (err == eofErr)
      err = noErr;
  }
  if (err == userCanceledErr)
    return;
  if (err != noErr) {
    alert(kAlertStopAlert, "\pThe file can't be opened.", "", NULL);
    return;
  }
  for (i = k = 0; i < n; i++)
    if (text[i] && !(text[i] == '\n' && i && text[i - 1] == '\r'))
      text[k++] = text[i] == '\n' ? '\r' : text[i];
  text[k] = 0;
  field = strstr(text, "PRIVATE KEY") && form.fields > PRIVATE ? PRIVATE : PUBLIC;
  go_to(field);
  on_white();
  TESetText(text, k, form.text[field]);
  TESetSelect(0, 0, form.text[field]);
  EraseRect(&form.box[field]);
  TEUpdate(&form.box[field], form.text[field]);
  on_gray();
  memset(text, 0, sizeof text);
}

/* Gives what is in the fields to ssh-keygen. Tells if the window is done. */
static int save(void) {
  static char keys[20000];
  static const char *said;
  char *check[] = {"ssh-keygen", "--check", "-", NULL}, *install[] = {"ssh-keygen", "--install", "--replace", "-", NULL}, *allow[] = {"ssh-keygen", "--allow", "-", NULL};
  size_t n = 0;
  int i, pair = form.fields > PRIVATE;
  if (!(*form.text[form.fields - 1])->teLength) {
    alert(kAlertStopAlert, pair ? "\pThe private key is missing." : "\pThe public key is missing.",
          pair ? "It is the text from BEGIN OPENSSH PRIVATE KEY to END OPENSSH PRIVATE KEY. The public key may be left out: it is also in the private one."
               : "It is a line that begins with ssh-ed25519.", NULL);
    return 0;
  }
  for (i = form.fields - 1; i >= 0; i--) {
    size_t k = (size_t)(*form.text[i])->teLength;
    if (n + k + 1 > sizeof keys)
      k = sizeof keys - n - 1;
    memcpy(keys + n, *(*form.text[i])->hText, k);
    n += k;
    keys[n++] = '\n';
  }
  said = pair ? run(KEYGEN, check, keys, n) : "";
  if (said && pair && access(public_key(), F_OK) == 0 &&
      !alert(kAlertCautionAlert, "\pReplace your key pair?",
             "This Mac has one already. It stays in the folder .ssh of your home folder as id_ed25519.old, but is not used any more.",
             "\pReplace"))
    said = NULL;
  if (said)
    said = run(KEYGEN, pair ? install : allow, keys, n);
  memset(keys, 0, sizeof keys);
  if (!said)
    return 0;
  if (!pair)
    alert(kAlertNoteAlert, "\pThe key is accepted.", said, NULL);
  else if (alert(kAlertNoteAlert, "\pThe key pair is saved.",
                 "ssh and git use it from now on. You can give the public key to other computers.", copy_it))
    copy_public_key();
  return 1;
}

static void form_menus(int on) {
  MenuHandle others[] = {GetMenuHandle(M_APPLE), file_menu, text_menu, window_menu, ssh_menu};
  int i;
  for (i = 0; i < 5; i++)
    if (on)
      EnableItem(others[i], 0);
    else
      DisableItem(others[i], 0);
  enable(edit_menu, E_CUT, !on);
  enable(edit_menu, E_COPY, !on);
  enable(edit_menu, E_PASTE, !on);
  enable(edit_menu, E_ALL, !on);
  DrawMenuBar();
}

static void ask_keys(int fields, ConstStr255Param title, const char *about) {
  static const struct { short left, right; const unsigned char *name; } places[BUTTONS] = {
      {12, 112, "\pFrom File\311"}, {298, 368, "\pCancel"}, {388, 458, "\pSave"}};
  Rect r;
  Boolean yes = true;
  int i, done = 0;
  short bottom = fields > PRIVATE ? 276 : 150;
  form.fields = fields;
  form.about = about;
  form.at = 0;
  SetRect(&r, 85, 60, 85 + 470, (short)(60 + bottom));
  NewCWindow(&form.record, &r, title, false, movableDBoxProc, (WindowPtr)-1, false, 0);
  SetRect(&form.box[PUBLIC], 12, 68, 458, 106);
  SetRect(&form.box[PRIVATE], 12, 134, 458, 232);
  on_white();
  for (i = 0; i < fields; i++) {
    r = form.box[i];
    InsetRect(&r, 3, 3);
    form.text[i] = TENew(&r, &r);
    TEAutoView(true, form.text[i]);
  }
  for (i = 0; i < BUTTONS; i++) {
    SetRect(&r, places[i].left, (short)(bottom - 32), places[i].right, (short)(bottom - 12));
    form.button[i] = NewControl(FORM, &r, places[i].name, true, 0, 0, 1, kControlPushButtonProc, 0);
  }
  SetControlData(form.button[B_SAVE], 0, kControlPushButtonDefaultTag, sizeof yes, (Ptr)&yes);
  TEActivate(form.text[0]);
  ShowWindow(FORM);
  on_gray();
  HiliteMenu(0);
  form_menus(0);
  InitCursor();
  while (!done && !quitting) {
    EventRecord ev;
    WindowPtr w;
    ControlHandle c;
    Point at;
    int press = -1;
    serve();
    on_white();
    TEIdle(form.text[form.at]);
    on_gray();
    if (!WaitNextEvent(everyEvent, &ev, 5, NULL))
      continue;
    if (ev.what == updateEvt && (WindowPtr)ev.message == FORM) {
      BeginUpdate(FORM);
      draw_form();
      EndUpdate(FORM);
    } else if (ev.what == updateEvt || ev.what == kHighLevelEvent || (ev.what == activateEvt && (WindowPtr)ev.message != FORM)) {
      event(&ev);
    } else if (ev.what == mouseDown) {
      short part = FindWindow(ev.where, &w);
      if (part == inMenuBar) {
        long choice = MenuSelect(ev.where);
        if (choice >> 16 == M_EDIT)
          form_edit((short)choice);
        HiliteMenu(0);
      } else if (w != FORM) {
        SysBeep(1);
      } else if (part == inDrag) {
        DragWindow(FORM, ev.where, &screen.screenBits.bounds);
      } else if (part == inContent) {
        on_gray();
        at = ev.where;
        GlobalToLocal(&at);
        if (FindControl(at, FORM, &c) && TrackControl(c, at, NULL)) {
          for (i = 0; i < BUTTONS; i++)
            if (form.button[i] == c)
              press = i;
        } else {
          for (i = 0; i < fields; i++)
            if (PtInRect(at, &form.box[i])) {
              go_to(i);
              on_white();
              TEClick(at, (ev.modifiers & shiftKey) != 0, form.text[i]);
            }
        }
      }
    } else if (ev.what == keyDown || ev.what == autoKey) {
      char ch = (char)(ev.message & charCodeMask);
      if (ev.modifiers & cmdKey) {
        if (ch == '.') {
          press = B_CANCEL;
        } else {
          long choice = MenuKey(ch);
          if (choice >> 16 == M_EDIT)
            form_edit((short)choice);
          HiliteMenu(0);
        }
      } else if (ch == 27) {
        press = B_CANCEL;
      } else if (ch == 3 || (ch == '\r' && form.at == PUBLIC)) {
        press = B_SAVE;
      } else if (ch == '\t') {
        go_to((form.at + 1) % fields);
      } else {
        TEHandle te = form.text[form.at];
        on_white();
        if (ch == 127) {                /* the key that deletes to the right */
          if ((*te)->selStart == (*te)->selEnd && (*te)->selEnd < (*te)->teLength)
            TESetSelect((*te)->selStart, (*te)->selEnd + 1, te);
          if ((*te)->selStart != (*te)->selEnd)
            TEDelete(te);
        } else if (ch == 8 || ch == '\r' || (ch >= 28 && ch <= 31) || (unsigned char)ch >= 32) {
          TEKey(ch, te);
        }
      }
    }
    if (press == B_CANCEL)
      done = 1;
    else if (press == B_FILE)
      from_file();
    else if (press == B_SAVE)
      done = save();
  }
  for (i = 0; i < fields; i++) {
    Handle h = (*form.text[i])->hText;
    memset(*h, 0, (size_t)GetHandleSize(h));      /* no private key stays in memory */
    TEDispose(form.text[i]);
  }
  CloseWindow(FORM);
  form_menus(1);
  adjust_menus();
}

static void ssh(short item) {
  int state = server_state();
  const char *said;
  if (item == S_ENABLE && state >= 0) {
    char *args[] = {"sshd", state ? "off" : "on", NULL};
    /* The check mark tells that it worked. */
    if ((said = run(SERVER, args, NULL, 0)) != NULL && strstr(said, "nobody"))
      alert(kAlertNoteAlert, "\pSSH Server", said, NULL);
  } else if (item == S_INSTALL) {
    char *args[] = {"sshd", "install", "--start", "/usr/lib/macbash", NULL};
    if (alert(kAlertCautionAlert, state < 0 ? "\pInstall the SSH server?" : "\pInstall the SSH server again?",
              "It starts with this Mac. Other computers whose key you have accepted can then use the shell and read and "
              "change all files here, over the network. Keys and settings that are here stay.",
              "\pInstall") && (said = run(SERVER, args, NULL, 0)) != NULL)
      alert(kAlertNoteAlert, "\pSSH Server", said, NULL);
  } else if (item == S_KEYS) {
    char *args[] = {"ssh-keygen", NULL};
    if (access(public_key(), F_OK) == 0) {       /* ssh-keygen would not replace it either */
      if (alert(kAlertNoteAlert, "\pYou have a key pair already.",
                "It is in the folder .ssh of your home folder: id_ed25519 (private) and id_ed25519.pub (public).", copy_it))
        copy_public_key();
    } else if (alert(kAlertNoteAlert, "\pGenerate a key pair?",
                     "The public key lets you log in to the computers that you give it to. The private key stays on this Mac. "
                     "Mac OS 9 has no strong source of random numbers: where that matters, make the keys on another computer.",
                     "\pGenerate") && run(KEYGEN, args, NULL, 0)) {
      if (alert(kAlertNoteAlert, "\pThe key pair is ready.",
                "It is in the folder .ssh of your home folder. Keep id_ed25519 private. Give the public key, id_ed25519.pub, to "
                "the computers that are to let you in.", copy_it))
        copy_public_key();
    }
  } else if (item == S_TAKE) {
    ask_keys(FIELDS, "\pInstall Key Pair",
             "Paste the keys that another computer has made for you: the files id_ed25519.pub and id_ed25519 in its .ssh folder. "
             "They must be of the kind ed25519, without a passphrase.");
  } else if (item == S_ALLOW) {
    ask_keys(PRIVATE, "\pAllow Public Key",
             "Paste the public key of a computer that may log in to this Mac: the file id_ed25519.pub in its .ssh folder.");
  } else if (item == S_COPY) {
    copy_public_key();
  }
}

/* ---- the Window menu ---- */

static void list_windows(void) {
  struct session *s = front();
  short n = 0;
  int i;
  while (CountMItems(window_menu))
    DeleteMenuItem(window_menu, 1);
  for (i = 0; i < SESSIONS; i++) {
    Str255 title;
    if (!sessions[i].used)
      continue;
    GetWTitle((WindowPtr)&sessions[i].record, title);
    AppendMenu(window_menu, "\p-x");             /* then its text, whose characters would mean something here */
    listed[n++] = &sessions[i];
    SetMenuItemText(window_menu, n, title[0] ? title : (ConstStr255Param)"\pbash");
    EnableItem(window_menu, n);
    if (n <= 9)
      SetItemCmd(window_menu, n, (short)('0' + n));
    CheckItem(window_menu, n, &sessions[i] == s);
  }
  if (!n)
    AppendMenu(window_menu, "\p(No Windows");
}

/* ---- events ---- */

static void enable(MenuHandle m, short item, int on) {
  if (on)
    EnableItem(m, item);
  else
    DisableItem(m, item);
}

static void adjust_text_menu(void);
static void text_item(short item);

static void adjust_menus(void) {
  struct session *s = front();
  SInt32 offset;
  int i, room = 0, state = server_state(), other = other_user();
  for (i = 0; i < SESSIONS; i++)
    room |= !sessions[i].used;
  enable(ssh_menu, S_ENABLE, state >= 0 && !other && access(SERVER, F_OK) == 0);
  CheckItem(ssh_menu, S_ENABLE, state > 0);
  enable(ssh_menu, S_INSTALL, !other && access(SERVER, F_OK) == 0);
  enable(ssh_menu, S_ALLOW, access(KEYGEN, F_OK) == 0); /* another user's own ~/.ssh/authorized_keys counts too */
  enable(ssh_menu, S_KEYS, access(KEYGEN, F_OK) == 0);
  enable(ssh_menu, S_TAKE, access(KEYGEN, F_OK) == 0);
  enable(ssh_menu, S_COPY, access(public_key(), F_OK) == 0);
  list_windows();
  adjust_text_menu();
  enable(file_menu, F_NEW, room);
  enable(file_menu, F_CLOSE, s != NULL);
  enable(edit_menu, E_COPY, s && s->from != s->to);
  enable(edit_menu, E_PASTE, s && s->master >= 0 && !paste && GetScrap(NULL, 'TEXT', &offset) > 0);
  enable(edit_menu, E_ALL, s != NULL);
}

static void about(void) {
  char version[64] = "";
  FILE *f = fopen("/usr/lib/macbash/version", "r");     /* the installer writes it */
  if (f) {
    if (fgets(version, sizeof version, f))
      version[strcspn(version, "\r\n")] = 0;
    fclose(f);
  }
  {
    char text[200];
    snprintf(text, sizeof text, "MacBash %s\n\nWindows with the shell bash in them. File > New opens another session.", version);
    alert(kAlertNoteAlert, "\pTerminal", text, NULL);
  }
}

static void menu(long choice) {
  struct session *s = front();
  short item = (short)choice;
  switch ((short)(choice >> 16)) {
  case M_APPLE:
    if (item == 1) {
      about();
    } else {
      Str255 name;
      GetMenuItemText(GetMenuHandle(M_APPLE), item, name);
      OpenDeskAcc(name);
    }
    break;
  case M_FILE:
    if (item == F_NEW)
      new_session();
    else if (item == F_CLOSE && s)
      close_session(s);
    else if (item == F_QUIT)
      quitting = 1;
    break;
  case M_EDIT:
    if (!s)
      break;
    if (item == E_COPY) {
      copy(s);
    } else if (item == E_PASTE) {
      paste_into(s);
    } else if (item == E_ALL) {
      s->from = s->alt ? s->pushed * s->cols : (s->pushed - s->old.count) * s->cols;
      s->to = (s->pushed + s->rows) * s->cols;
      all_dirty(s);
    }
    break;
  case M_TEXT: text_item(item); break;
  case M_SSH: ssh(item); break;
  case M_WINDOW:
    if (item > 0 && item <= SESSIONS && listed[item - 1] && listed[item - 1]->used)
      SelectWindow((WindowPtr)&listed[item - 1]->record);
    break;
  }
  HiliteMenu(0);
}

static void key(const EventRecord *ev) {
  struct session *s = front();
  unsigned char c = ev->message & charCodeMask;
  int code = (ev->message & keyCodeMask) >> 8;
  const char *text = NULL;
  char out[4];
  if (ev->modifiers & cmdKey) {
    if (c == '.') {
      if (s)
        type(s, "\003", 1);
    } else if (ev->what == keyDown) {
      adjust_menus();
      menu(MenuKey((char)(c == '=' ? '+' : c)));        /* the same key, without Shift */
    }
    return;
  }
  if (!s)
    return;
  if (!s->alt && (code == 0x74 || code == 0x79 || code == 0x73 || code == 0x77) &&
      ((ev->modifiers & shiftKey) || code == 0x74 || code == 0x79)) {   /* a page up or down; with Shift the start and the end */
    int page = s->rows > 2 ? s->rows - 1 : 1;
    look_back(s, code == 0x74 ? s->back + page : code == 0x79 ? s->back - page : code == 0x73 ? s->old.count : 0);
    return;
  }
  deselect(s);
  look_back(s, 0);
  switch (code) {
  case 0x7E: text = "\033[A"; break;
  case 0x7D: text = "\033[B"; break;
  case 0x7C: text = ev->modifiers & optionKey ? "\033f" : "\033[C"; break;
  case 0x7B: text = ev->modifiers & optionKey ? "\033b" : "\033[D"; break;
  case 0x73: text = "\033[H"; break;
  case 0x77: text = "\033[F"; break;
  case 0x74: text = "\033[5~"; break;
  case 0x79: text = "\033[6~"; break;
  case 0x75: text = "\033[3~"; break;
  case 0x33: text = "\177"; break;
  case 0x4C: text = "\r"; break;
  case 0x30: text = ev->modifiers & shiftKey ? "\033[Z" : "\t"; break;
  }
  if (text)
    type(s, text, strlen(text));
  else if (c >= 32 || (ev->modifiers & ControlKey) || c == '\r' || c == 27)
    type(s, out, (size_t)utf8(c, out));
  blink = 1;
  blinked = TickCount();
  mark(s, s->row);
}

static long cell(struct session *s, Point p) {
  int r = (p.v - MARGIN) / height, c = (p.h - MARGIN + width / 2) / width;
  long base = (s->pushed - s->back) * s->cols;
  if (p.v < MARGIN)
    return base;
  if (r >= s->rows)
    return base + s->rows * s->cols;
  return base + r * s->cols + (c < 0 ? 0 : c > s->cols ? s->cols : c);
}

static void track(struct session *s, Point where, int more) {
  long anchor;
  unsigned long next = 0;
  SetPort((WindowPtr)&s->record);
  GlobalToLocal(&where);
  if (more && s->from != s->to) {       /* with Shift: from the farther end */
    long at = cell(s, where);
    anchor = labs(at - s->from) > labs(at - s->to) ? s->from : s->to;
  } else {
    deselect(s);
    anchor = cell(s, where);
  }
  do {
    long at;
    GetMouse(&where);
    if (TickCount() >= next) {          /* past the edge: the text moves along */
      if (where.v < 0)
        look_back(s, s->back + 1 - where.v / height);
      else if (where.v > window_height(s->rows))
        look_back(s, s->back - 1 - (where.v - window_height(s->rows)) / height);
      next = TickCount() + 2;
    }
    at = cell(s, where);
    if ((at < anchor ? at : anchor) != s->from || (at < anchor ? anchor : at) != s->to) {
      s->from = at < anchor ? at : anchor;
      s->to = at < anchor ? anchor : at;
      all_dirty(s);
    }
    draw(s);
  } while (StillDown());
}

/* While the mouse is down in a scroll bar */
static pascal void scrolling(ControlHandle bar, short part) {
  struct session *s = (struct session *)GetControlReference(bar);
  int page = s->rows > 2 ? s->rows - 1 : 1;
  switch (part) {
  case kControlUpButtonPart: look_back(s, s->back + 1); break;
  case kControlDownButtonPart: look_back(s, s->back - 1); break;
  case kControlPageUpPart: look_back(s, s->back + page); break;
  case kControlPageDownPart: look_back(s, s->back - page); break;
  case kControlIndicatorPart: look_back(s, s->old.count - GetControlValue(bar)); break;
  }
  draw(s);
}

static int in_bar(struct session *s, Point where) {
  static ControlActionUPP action;
  ControlHandle hit;
  short part;
  if (!action)
    action = NewControlActionUPP(scrolling);
  SetPort((WindowPtr)&s->record);
  GlobalToLocal(&where);
  if (where.h < s->record.port.portRect.right - BAR)
    return 0;
  part = FindControl(where, (WindowPtr)&s->record, &hit);
  if (part && hit == s->bar)
    TrackControl(hit, where, action);
  return 1;
}

/* Whole characters, as many as fit into wide by high points */
static void fit(struct session *s, int w, int h) {
  int cols = (w - 2 * MARGIN - BAR) / width, rows = (h - 2 * MARGIN) / height;
  WindowPtr window = (WindowPtr)&s->record;
  cols = cols < LEAST_COLS ? LEAST_COLS : cols > MOST_COLS ? MOST_COLS : cols;
  rows = rows < LEAST_ROWS ? LEAST_ROWS : rows > MOST_ROWS ? MOST_ROWS : rows;
  SetPort(window);
  resize(s, cols, rows);
  SizeWindow(window, window_width(s->cols), window_height(s->rows), true);
  EraseRect(&window->portRect);
  if (s->bar) {
    HideControl(s->bar);
    place_bar(s);
    ShowControl(s->bar);
  }
  InvalRect(&window->portRect);
}

static void grow(struct session *s, Point where) {
  Rect limits;
  long size;
  SetRect(&limits, window_width(LEAST_COLS), window_height(LEAST_ROWS), (short)(window_width(MOST_COLS) + 1), (short)(window_height(MOST_ROWS) + 1));
  size = GrowWindow((WindowPtr)&s->record, where, &limits);
  if (size) {
    fit(s, (short)size, (short)(size >> 16));
    s->want_cols = s->cols;
    s->want_rows = s->rows;
  }
}

/* The zoom box: as high and wide as the screen, and back */
static void zoom(struct session *s, short part) {
  WindowPtr w = (WindowPtr)&s->record;
  if (part == inZoomOut && s->record.dataHandle) {
    Rect all = screen.screenBits.bounds;
    int left = all.left + 7, top = all.top + LMGetMBarHeight() + 24, cols = (all.right - 7 - left - window_width(0)) / width,
        rows = (all.bottom - 8 - top - window_height(0)) / height;
    SetRect(&(*(WStateData **)s->record.dataHandle)->stdState, (short)left, (short)top,
            (short)(left + window_width(cols > MOST_COLS ? MOST_COLS : cols)), (short)(top + window_height(rows > MOST_ROWS ? MOST_ROWS : rows)));
  }
  SetPort(w);
  EraseRect(&w->portRect);
  ZoomWindow(w, part, w == FrontWindow());
  fit(s, w->portRect.right - w->portRect.left, w->portRect.bottom - w->portRect.top);
  s->want_cols = s->cols;
  s->want_rows = s->rows;
}

/* ---- the size of the text ---- */

/* The size for lists and icons in the control panel Appearance (Fonts): the one that the user sets for all programs */
static int system_size(void) {
#if !TARGET_CPU_68K
  Str255 name;
  SInt16 size = 0;
  Style style;
  if (GetThemeFont(kThemeViewsFont, smSystemScript, name, &size, &style) == noErr && size >= 6 && size <= 72)
    return size;
#endif
  return 9;
}

static void measure(void) {
  FontInfo fi;
  GrafPort port;                /* no window may have one yet */
  GrafPtr was;
  GetPort(&was);
  OpenPort(&port);
  TextFont(kFontIDMonaco);
  TextSize((short)size_now);
  GetFontInfo(&fi);
  width = CharWidth('M');       /* widMax is that of the widest one, of letters without a bitmap too */
  ClosePort(&port);
  SetPort(was);
  ascent = fi.ascent;
  leading = fi.leading;
  height = fi.ascent + fi.descent + fi.leading;
}

/* Uses the size that is chosen, if it is another one now. The windows keep their columns and rows, as far as the
   screen has room for them, and get back those that they lost when there is room again. */
static void use_size(void) {
  int size = chosen ? chosen : system_size(), i, cols, rows;
  if (size == size_now)
    return;
  size_now = size;
  measure();
  most(&cols, &rows);
  for (i = 0; i < SESSIONS; i++) {
    struct session *s = &sessions[i];
    WindowPtr w = (WindowPtr)&s->record;
    Point at = {0, 0};
    int left, top;
    if (!s->used)
      continue;
    SetPort(w);
    TextSize((short)size);
    fit(s, window_width(s->want_cols < cols ? s->want_cols : cols), window_height(s->want_rows < rows ? s->want_rows : rows));
    unknown(s);
    LocalToGlobal(&at);
    if (PtInRect(at, &screen.screenBits.bounds)) {      /* not on another screen */
      left = on_screen(at.h, window_width(s->cols), screen.screenBits.bounds.right, 7);
      top = on_screen(at.v, window_height(s->rows), screen.screenBits.bounds.bottom, LMGetMBarHeight() + 24);
      if (left < at.h || top < at.v)
        MoveWindow(w, (short)(left < at.h ? left : at.h), (short)(top < at.v ? top : at.v), false);
    }
  }
}

/* The file "Terminal Preferences" in the Preferences folder: "size 12" or "size system" */
static short preferences(int write) {
  FSSpec file;
  short volume, ref = 0;
  long id;
  OSErr err;
  if (FindFolder(kOnSystemDisk, kPreferencesFolderType, write ? kCreateFolder : kDontCreateFolder, &volume, &id))
    return 0;
  err = FSMakeFSSpec(volume, id, "\pTerminal Preferences", &file);
  if (err == fnfErr && write)
    err = FSpCreate(&file, 'bTrm', 'pref', smSystemScript);
  if (err || FSpOpenDF(&file, write ? fsRdWrPerm : fsRdPerm, &ref))
    return 0;
  return ref;
}

static void load_preferences(void) {
  char text[64];
  long n = sizeof text - 1;
  short ref = preferences(0);
  int size;
  if (!ref)
    return;
  FSRead(ref, &n, text);        /* eofErr: the file is shorter, as it should be */
  FSClose(ref);
  text[n > 0 ? n : 0] = 0;
  if (sscanf(text, "size %d", &size) == 1 && size >= 6 && size <= 72)
    chosen = size;
}

static void choose_size(int size) {
  char text[64];
  long n;
  short ref;
  chosen = size;
  use_size();
  ref = preferences(1);
  if (!ref)
    return;                     /* a locked disk: the size holds until Quit */
  n = size ? sprintf(text, "size %d\r", size) : sprintf(text, "size system\r");
  if (FSWrite(ref, &n, text) == noErr)
    SetEOF(ref, n);
  FSClose(ref);
}

static void text_item(short item) {
  int i;
  if (item == Z_SYSTEM) {
    choose_size(0);
  } else if (item == Z_LARGER) {
    for (i = 0; i < SIZES - 1 && sizes[i] <= size_now; i++)
      ;
    if (sizes[i] > size_now)
      choose_size(sizes[i]);
  } else if (item == Z_SMALLER) {
    for (i = SIZES - 1; i > 0 && sizes[i] >= size_now; i--)
      ;
    if (sizes[i] < size_now)
      choose_size(sizes[i]);
  } else if (item >= Z_FIRST && item < Z_FIRST + SIZES) {
    choose_size(sizes[item - Z_FIRST]);
  }
}

static void adjust_text_menu(void) {
  Str255 text;
  int i;
  text[0] = (unsigned char)sprintf((char *)text + 1, "Same as System (%d)", system_size());
  SetMenuItemText(text_menu, Z_SYSTEM, text);
  CheckItem(text_menu, Z_SYSTEM, !chosen);
  for (i = 0; i < SIZES; i++)
    CheckItem(text_menu, (short)(Z_FIRST + i), chosen == sizes[i]);
  enable(text_menu, Z_LARGER, size_now < sizes[SIZES - 1]);
  enable(text_menu, Z_SMALLER, size_now > sizes[0]);
}

static void click(EventRecord *ev) {
  WindowPtr w;
  struct session *s;
  short part = FindWindow(ev->where, &w);
  s = session_of(w);
  switch (part) {
  case inMenuBar:
    adjust_menus();
    menu(MenuSelect(ev->where));
    break;
  case inSysWindow: SystemClick(ev, w); break;
  case inDrag: DragWindow(w, ev->where, &screen.screenBits.bounds); break;
  case inGoAway:
    if (s && TrackGoAway(w, ev->where))
      close_session(s);
    break;
  case inContent:
    if (w != FrontWindow())
      SelectWindow(w);
    else if (s && !in_bar(s, ev->where))
      track(s, ev->where, (ev->modifiers & shiftKey) != 0);
    break;
  case inGrow:
    if (s)
      grow(s, ev->where);
    break;
  case inZoomIn: case inZoomOut:
    if (s && TrackBox(w, ev->where, part))
      zoom(s, part);
    break;
  }
}

static void activate(struct session *s, int on) {
  if (s) {
    s->active = on;
    mark(s, s->row);
    SetPort((WindowPtr)&s->record);
    if (s->bar)
      HiliteControl(s->bar, on && !s->alt ? 0 : 255);
    draw_corner(s);
  }
}

static void event(EventRecord *ev) {
  WindowPtr w;
  switch (ev->what) {
  case keyDown:
  case autoKey: key(ev); break;
  case mouseDown: click(ev); break;
  case updateEvt:
    w = (WindowPtr)ev->message;
    if (session_of(w))
      draw(session_of(w));      /* what has changed elsewhere: below only the update region is drawn */
    BeginUpdate(w);
    if (session_of(w)) {
      SetPort(w);
      EraseRect(&w->portRect);
      unknown(session_of(w));
      draw(session_of(w));
      DrawControls(w);
      draw_corner(session_of(w));
    }
    EndUpdate(w);
    break;
  case activateEvt: activate(session_of((WindowPtr)ev->message), (ev->modifiers & activeFlag) != 0); break;
  case osEvt:
    if ((unsigned long)ev->message >> 24 == suspendResumeMessage) {
      activate(front(), ev->message & resumeFlag);
      use_size();
      if ((ev->message & resumeFlag) && !FrontWindow())
        new_session();
    }
    break;
  case kHighLevelEvent: AEProcessAppleEvent(ev); break;
  }
}

static pascal OSErr on_open(const AppleEvent *ev, AppleEvent *reply, long ref) {
  (void)ev, (void)reply, (void)ref;
  if (!FrontWindow())
    new_session();
  return noErr;
}

/* Whether the start of a file is text: no byte is 0. */
static int is_text(const char *path) {
  char start[1024];
  int fd = open(path, O_RDONLY);
  ssize_t n = fd < 0 ? 0 : read(fd, start, sizeof start);
  if (fd >= 0)
    close(fd);
  return n <= 0 || !memchr(start, 0, (size_t)n);
}

/* Files that were opened in the Finder: each in the editor, in a window of its own. */
static pascal OSErr on_documents(const AppleEvent *ev, AppleEvent *reply, long ref) {
  AEDescList list;
  long i, count = 0;
  OSErr err = AEGetParamDesc((AppleEvent *)ev, keyDirectObject, typeAEList, &list);
  (void)reply, (void)ref;
  if (err != noErr)
    return err;
  AECountItems(&list, &count);
  for (i = 1; i <= count; i++) {
    FSSpec file;
    AEKeyword word;
    DescType type;
    Size got;
    char path[1200], *folder, text[400];
    size_t n;
    if (AEGetNthPtr(&list, i, typeFSS, &word, &type, &file, sizeof file, &got) != noErr ||
        !(folder = __mac_folder_path(file.vRefNum, file.parID, NULL, 0)))
      continue;
    n = strlen(folder);
    if (n + 3 * file.name[0] + 2 > sizeof path) {
      free(folder);
      continue;
    }
    memcpy(path, folder, n);
    free(folder);
    if (path[n - 1] != '/')
      path[n++] = '/';
    if (sizeof path - n < 256 || !__mac_long_name(file.vRefNum, file.parID, file.name, path + n))
      __mac_posix_name(file.name, path + n, sizeof path - n);
    if (is_text(path)) {
      open_session(path);
    } else {
      snprintf(text, sizeof text, "%.*s has other data in it, and an editor would damage it.", file.name[0], file.name + 1);
      alert(kAlertCautionAlert, "\pThis is not a text file.", text, NULL);
    }
  }
  AEDisposeDesc(&list);
  return noErr;
}

static pascal OSErr on_quit(const AppleEvent *ev, AppleEvent *reply, long ref) {
  (void)ev, (void)reply, (void)ref;
  quitting = 1;
  return noErr;
}

static void set_up(void) {
  ProcessSerialNumber self = {0, kCurrentProcess};
  ProcessInfoRec about = {0};
  FSSpec here;
  MenuHandle apple;
  int i;
  MaxApplZone();
  for (i = 0; i < 10; i++)
    MoreMasters();
  InitGraf(&screen.thePort);
  InitFonts();
  InitWindows();
  InitMenus();
  TEInit();
  InitDialogs(NULL);
  InitCursor();
  about.processInfoLength = sizeof about;
  about.processAppSpec = &here;
  if (GetProcessInformation(&self, &about) == noErr)
    tell_finder(here.vRefNum, here.parID, here.name, 0);
  AEInstallEventHandler(kCoreEventClass, kAEOpenApplication, NewAEEventHandlerUPP(on_open), 0, false);
  AEInstallEventHandler(kCoreEventClass, 'rapp', NewAEEventHandlerUPP(on_open), 0, false);
  AEInstallEventHandler(kCoreEventClass, kAEOpenDocuments, NewAEEventHandlerUPP(on_documents), 0, false);
  AEInstallEventHandler(kCoreEventClass, kAEQuitApplication, NewAEEventHandlerUPP(on_quit), 0, false);
  apple = NewMenu(M_APPLE, "\p\024");
  AppendMenu(apple, "\pAbout Terminal\311;(-");
  AppendResMenu(apple, 'DRVR');
  InsertMenu(apple, 0);
  file_menu = NewMenu(M_FILE, "\pFile");
  AppendMenu(file_menu, "\pNew/N;Close/W;(-;Quit/Q");
  InsertMenu(file_menu, 0);
  edit_menu = NewMenu(M_EDIT, "\pEdit");
  AppendMenu(edit_menu, "\p(Undo/Z;(-;(Cut/X;Copy/C;Paste/V;(Clear;(-;Select All/A");
  InsertMenu(edit_menu, 0);
  text_menu = NewMenu(M_TEXT, "\pText");
  AppendMenu(text_menu, "\px;(-");
  for (i = 0; i < SIZES; i++) {
    Str255 text;
    text[0] = (unsigned char)sprintf((char *)text + 1, "%d Point", sizes[i]);
    AppendMenu(text_menu, text);
  }
  AppendMenu(text_menu, "\p(-;Larger/+;Smaller/-");
  InsertMenu(text_menu, 0);
  window_menu = NewMenu(M_WINDOW, "\pWindow");
  InsertMenu(window_menu, 0);
  ssh_menu = NewMenu(M_SSH, "\pSSH");
  AppendMenu(ssh_menu, "\pEnable SSH Server;Install SSH Server\311;(-;Allow Public Key\311;(-;Generate Key Pair\311;Install Key Pair\311;Copy Public Key");
  InsertMenu(ssh_menu, 0);
  DrawMenuBar();
  SetPort((GrafPtr)LMGetWMgrPort());
  load_preferences();
  size_now = chosen ? chosen : system_size();
  measure();
  /* "/" is the folder that the installer has made an alias of (docs/layout.md), else the one that this program is in. */
  if (!mac_unix_root()) {
    char here[1024];
    if (getcwd(here, sizeof here)) {
      setenv("UNIX_ROOT", here, 1);
      mac_unix_root_again();
    }
  }
  mac_spawn_copies(1);
  signal(SIGPIPE, SIG_IGN);
}

int main(void) {
  EventRecord ev;
  int i, left;
  unsigned long until, look = 0;
  set_up();
  while (!quitting) {
    int busy = serve();
    struct session *s = front();
    if (TickCount() >= look) {  /* the system's size may be another one now */
      use_size();
      look = TickCount() + 60;
    }
    if (s && s->active && TickCount() - blinked >= (unsigned long)GetCaretTime()) {
      blink = !blink;
      blinked = TickCount();
      mark(s, s->row);
    }
    if (WaitNextEvent(everyEvent, &ev, busy ? 0 : mac_idle_ticks(), NULL))
      event(&ev);
  }
  for (i = 0; i < SESSIONS; i++)
    if (sessions[i].used)
      close_session(&sessions[i]);
  /* The programs end now, and still need this one a moment. */
  until = TickCount() + 5 * 60;
  do {
    WaitNextEvent(0, &ev, 2, NULL);
    serve();
    for (left = i = 0; i < NOTES; i++)
      left |= ended[i] != 0;
  } while (left && TickCount() < until);
  return 0;
}
