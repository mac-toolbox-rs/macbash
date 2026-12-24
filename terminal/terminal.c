/* Terminal: windows with a shell in each, on Mac OS 9.
 *
 * Every window is a session of its own: a terminal (openpty) and the program bin/bash on it, beside this program. Closing the window closes the terminal, and that ends what runs on it (SIGHUP). The programs of a
 * session run in the background; the windows, the menus and the keys are here.
 *
 * All state is in static memory, so windows that come and go leave no holes in it. */
#include <AppleEvents.h>
#include <Dialogs.h>
#include <Events.h>
#include <Fonts.h>
#include <Memory.h>
#include <Menus.h>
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
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

enum { COLS = 80, ROWS = 24, MARGIN = 4, SESSIONS = 12, NOTES = 16 };
enum { M_APPLE = 128, M_FILE, M_EDIT };
enum { F_NEW = 1, F_CLOSE, F_QUIT = 4 };
enum { E_UNDO = 1, E_CUT = 3, E_COPY, E_PASTE, E_CLEAR, E_ALL = 8 };

/* A cell's look: a color (0 to 15) when COLOR is set, bold, inverse, and in the high byte the color behind it when
   BACK is set. */
enum { COLOR = 0x10, BOLD = 0x20, INVERSE = 0x40, BACK = 0x80, BEHIND = 0xF00 };

struct session {
  WindowRecord record;
  int used, active;
  int master;                   /* -1: the program has ended, and the window shows why */
  pid_t pid;
  unsigned long began;
  char text[ROWS][COLS];        /* MacRoman */
  unsigned short look[ROWS][COLS];
  char dirty[ROWS], wrapped[ROWS];
  int row, col, attr, top, bottom, hidden, nowrap;
  int saved_row, saved_col, saved_attr;
  int esc, params, param[8], private;   /* an escape sequence that has begun */
  char title[64];
  int titled;
  unsigned char u8[4];          /* a character that has begun */
  int u8have, u8need;
  int from, to;                 /* the selection: cells from <= i < to; none when equal */
};
static struct session sessions[SESSIONS];
static pid_t ended[NOTES];      /* closed, and not waited for yet */

static char *paste;             /* what is still to be typed, and where */
static size_t paste_at, paste_size;
static struct session *paste_to;

static QDGlobals screen;
static MenuHandle file_menu, edit_menu;
static int width, height, ascent, quitting, blink = 1;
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

/* ---- drawing ---- */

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

static int look_at(const struct session *s, int r, int c) {
  int at = r * COLS + c, look = s->look[r][c];
  return at >= s->from && at < s->to ? look ^ INVERSE : look;
}

static void draw_row(struct session *s, int r) {
  int c = 0;
  short y = (short)(MARGIN + r * height);
  while (c < COLS) {
    int start = c, look = look_at(s, r, c);
    RGBColor ink = look & COLOR ? colors[look & 15] : black, paper = look & BACK ? papers[look >> 8] : white;
    while (c < COLS && look_at(s, r, c) == look)
      c++;
    RGBForeColor(look & INVERSE ? &paper : &ink);
    RGBBackColor(look & INVERSE ? &ink : &paper);
    TextMode(srcCopy);          /* with the background: no flicker */
    MoveTo((short)(MARGIN + start * width), (short)(y + ascent));
    DrawText(s->text[r], (short)start, (short)(c - start));
    if (look & BOLD) {          /* a second time, a point to the right: the width stays */
      TextMode(srcOr);
      MoveTo((short)(MARGIN + start * width + 1), (short)(y + ascent));
      DrawText(s->text[r], (short)start, (short)(c - start));
    }
  }
  RGBForeColor(&black);
  RGBBackColor(&white);
  if (r == s->row && !s->hidden && s->master >= 0 && (blink || !s->active)) {
    Rect box;
    c = s->col < COLS ? s->col : COLS - 1;
    SetRect(&box, (short)(MARGIN + c * width), y, (short)(MARGIN + (c + 1) * width), (short)(y + height));
    if (s->active)
      InvertRect(&box);
    else
      FrameRect(&box);
  }
}

static void draw(struct session *s) {
  int r;
  SetPort((WindowPtr)&s->record);
  for (r = 0; r < ROWS; r++)
    if (s->dirty[r]) {
      s->dirty[r] = 0;
      draw_row(s, r);
    }
}

static void all_dirty(struct session *s) {
  memset(s->dirty, 1, sizeof s->dirty);
}

/* ---- the screen that the programs write to ---- */

static void deselect(struct session *s) {
  if (s->from != s->to)
    all_dirty(s);
  s->from = s->to = 0;
}

/* The cells from to to - 1 change: what is selected stays so while its own text does. */
static void touch(struct session *s, int from, int to) {
  if (from < s->to && to > s->from)
    deselect(s);
}

static void blank(struct session *s, int from, int to) {
  int i;
  touch(s, from, to);
  for (i = from; i < to; i++) {
    s->text[i / COLS][i % COLS] = ' ';
    s->look[i / COLS][i % COLS] = 0;
    s->dirty[i / COLS] = 1;
    if (i % COLS == COLS - 1)
      s->wrapped[i / COLS] = 0;
  }
}

/* Moves the rows top to bottom - 1 up by n, or down when n is less than 0. */
static void scroll(struct session *s, int top, int bottom, int n) {
  int rows = bottom - top, k = n < 0 ? -n : n, r;
  if (k > rows)
    k = rows;
  if (s->from != s->to) {       /* the selection moves with its text, if all of it stays */
    int least = (n < 0 ? top : top + k) * COLS, most = (n < 0 ? bottom - k : bottom) * COLS, by = (n < 0 ? k : -k) * COLS;
    if (s->from >= least && s->to <= most) {
      s->from += by;
      s->to += by;
    } else {
      touch(s, top * COLS, bottom * COLS);
    }
  }
  if (rows > k) {
    int to = n < 0 ? top + k : top, from = n < 0 ? top : top + k;
    memmove(s->text[to], s->text[from], (size_t)(rows - k) * COLS);
    memmove(s->look[to], s->look[from], (size_t)(rows - k) * sizeof s->look[0]);
    memmove(&s->wrapped[to], &s->wrapped[from], (size_t)(rows - k));
  }
  if (n < 0)
    blank(s, top * COLS, (top + k) * COLS);
  else
    blank(s, (bottom - k) * COLS, bottom * COLS);
  for (r = top; r < bottom; r++)
    s->dirty[r] = 1;
}

static void line_feed(struct session *s) {
  if (s->row == s->bottom - 1)
    scroll(s, s->top, s->bottom, 1);
  else if (s->row < ROWS - 1)
    s->row++;
}

static void put(struct session *s, char c) {
  if (s->col >= COLS && s->nowrap) {
    s->col = COLS - 1;          /* the rest of the line takes turns in the last column */
  } else if (s->col >= COLS) {
    s->wrapped[s->row] = 1;
    s->col = 0;
    line_feed(s);
  }
  touch(s, s->row * COLS + s->col, s->row * COLS + s->col + 1);
  s->text[s->row][s->col] = c;
  s->look[s->row][s->col++] = (unsigned short)s->attr;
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

static int within(int v, int n) {
  return v < 0 ? 0 : v >= n ? n - 1 : v;
}

static void reset(struct session *s) {
  s->row = s->col = s->attr = s->top = s->hidden = s->esc = s->u8need = 0;
  s->saved_row = s->saved_col = s->saved_attr = s->nowrap = 0;
  s->bottom = ROWS;
  blank(s, 0, ROWS * COLS);
}

static void type(struct session *s, const char *text, size_t n);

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
  int a = s->param[0] ? s->param[0] : 1, at, end = (s->row + 1) * COLS, i;
  if (s->private) {
    if (s->private == '?' && (c == 'h' || c == 'l')) {
      if (s->param[0] == 25)
        s->hidden = c == 'l';
      else if (s->param[0] == 7)
        s->nowrap = c == 'l';
      else if (s->param[0] == 1049 || s->param[0] == 47)
        blank(s, 0, ROWS * COLS);       /* no second screen, but a clean one */
    }
    return;
  }
  if (s->col >= COLS && c != 'm' && c != 'n')
    s->col = COLS - 1;
  at = s->row * COLS + s->col;
  switch (c) {
  case 'A': s->row = within(s->row - a, ROWS); break;
  case 'B': case 'e': s->row = within(s->row + a, ROWS); break;
  case 'C': case 'a': s->col = within(s->col + a, COLS); break;
  case 'D': s->col = within(s->col - a, COLS); break;
  case 'E': s->row = within(s->row + a, ROWS); s->col = 0; break;
  case 'F': s->row = within(s->row - a, ROWS); s->col = 0; break;
  case 'G': case '`': s->col = within(a - 1, COLS); break;
  case 'd': s->row = within(a - 1, ROWS); break;
  case 'H': case 'f':
    s->row = within(a - 1, ROWS);
    s->col = within(s->param[1] - 1, COLS);
    break;
  case 'J':
    if (s->param[0] < 3)
      blank(s, s->param[0] ? 0 : at, s->param[0] == 1 ? at + 1 : ROWS * COLS);
    break;
  case 'K':
    if (s->param[0] < 3)
      blank(s, s->param[0] ? s->row * COLS : at, s->param[0] == 1 ? at + 1 : end);
    break;
  case 'X': blank(s, at, at + a < end ? at + a : end); break;
  case 'P': case '@':
    touch(s, s->row * COLS + s->col, (s->row + 1) * COLS);
    if (a > COLS - s->col)
      a = COLS - s->col;
    i = COLS - s->col - a;
    if (c == 'P') {
      memmove(&s->text[s->row][s->col], &s->text[s->row][s->col + a], (size_t)i);
      memmove(&s->look[s->row][s->col], &s->look[s->row][s->col + a], (size_t)i * sizeof s->look[0][0]);
      blank(s, end - a, end);
    } else {
      memmove(&s->text[s->row][s->col + a], &s->text[s->row][s->col], (size_t)i);
      memmove(&s->look[s->row][s->col + a], &s->look[s->row][s->col], (size_t)i * sizeof s->look[0][0]);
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
    s->top = within(a - 1, ROWS);
    s->bottom = s->param[1] ? within(s->param[1] - 1, ROWS) + 1 : ROWS;
    if (s->bottom - s->top < 2) {
      s->top = 0;
      s->bottom = ROWS;
    }
    s->row = s->col = 0;
    break;
  case 's': s->saved_row = s->row; s->saved_col = s->col; break;
  case 'u': s->row = s->saved_row; s->col = s->saved_col; break;
  case 'n': {
    char answer[24];
    if (s->param[0] == 6)
      type(s, answer, (size_t)sprintf(answer, "\033[%d;%dR", s->row + 1, (s->col < COLS ? s->col : COLS - 1) + 1));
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
  name[0] = (unsigned char)(s->titled - 2);
  memcpy(name + 1, t + 2, name[0]);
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
  s->dirty[s->row] = 1;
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
        if (s->col >= COLS)
          s->col = COLS - 1;
        if (s->col)
          s->col--;
        break;
      case '\t': s->col = within((s->col / 8 + 1) * 8, COLS); break;
      case 7: SysBeep(1); break;
      }
    }
    s->dirty[row] = s->dirty[s->row] = 1;
  }
}

static void say(struct session *s, const char *text) {
  output(s, (const unsigned char *)text, strlen(text));
}

/* ---- sessions ---- */

static int start_shell(struct session *s) {
  char var[4][1200];
  char *args[] = {"bash", "--login", "--no-config", "-i", NULL};
  char *env[] = {var[0], var[1], var[2], "PATH=/usr/bin", "TMPDIR=/tmp", "TERM=xterm", "TERM_PROGRAM=Terminal",
                 getenv("UNIX_ROOT") ? var[3] : NULL, NULL};
  struct passwd *user = getpwuid(getuid());
  const char *home = user ? user->pw_dir : "/";
  posix_spawn_file_actions_t a;
  struct winsize size;
  int slave, err, i;
  memset(&size, 0, sizeof size);
  size.ws_row = ROWS;
  size.ws_col = COLS;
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

static void new_session(void) {
  static int count;
  struct session *s = NULL;
  Rect bounds;
  Str255 title;
  char text[200];
  int i, err, step;
  for (i = 0; i < SESSIONS && !s; i++)
    if (!sessions[i].used)
      s = &sessions[i];
  if (!s) {
    SysBeep(1);
    return;
  }
  memset(s, 0, sizeof *s);
  step = count++ % 8 * 20;
  SetRect(&bounds, (short)(8 + step), (short)(44 + step), (short)(8 + step + 2 * MARGIN + COLS * width),
          (short)(44 + step + 2 * MARGIN + ROWS * height));
  title[0] = (unsigned char)sprintf((char *)title + 1, "bash %d", count);
  NewCWindow(&s->record, &bounds, title, false, noGrowDocProc, (WindowPtr)-1, true, 0);
  s->used = 1;
  s->began = TickCount();
  s->master = -1;
  reset(s);
  SetPort((WindowPtr)&s->record);
  TextFont(kFontIDMonaco);
  TextSize(9);
  ShowWindow((WindowPtr)&s->record);
  err = start_shell(s);
  if (err) {
    snprintf(text, sizeof text, "Can't start bash: %s\r\n\r\n%s", strerror(err),
             err == ENOENT   ? "The program bash must be in the folder usr:bin beside Terminal."
             : err == ENOMEM ? "There is not enough memory. Close another session or quit a program."
                             : "Close this window, and try File > New again.");
    say(s, text);
  }
}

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
  CloseWindow((WindowPtr)&s->record);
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
      s->dirty[s->row] = 1;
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
  static char text[ROWS * (COLS + 1)];
  long n = 0;
  int r;
  for (r = s->from / COLS; r * COLS < s->to; r++) {
    int a = r * COLS < s->from ? s->from % COLS : 0, b = (r + 1) * COLS > s->to ? s->to % COLS : COLS;
    long line = n;
    memcpy(text + n, s->text[r] + a, (size_t)(b - a));
    n += b - a;
    if ((r + 1) * COLS < s->to && !s->wrapped[r]) {
      while (n > line && text[n - 1] == ' ')
        n--;
      text[n++] = '\r';
    }
  }
  while (n && (text[n - 1] == ' ' || text[n - 1] == '\r'))
    n--;
  ZeroScrap();
  PutScrap(n, 'TEXT', text);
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

/* ---- events ---- */

static void enable(MenuHandle m, short item, int on) {
  if (on)
    EnableItem(m, item);
  else
    DisableItem(m, item);
}

static void adjust_menus(void) {
  struct session *s = front();
  SInt32 offset;
  int i, room = 0;
  for (i = 0; i < SESSIONS; i++)
    room |= !sessions[i].used;
  enable(file_menu, F_NEW, room);
  enable(file_menu, F_CLOSE, s != NULL);
  enable(edit_menu, E_COPY, s && s->from != s->to);
  enable(edit_menu, E_PASTE, s && s->master >= 0 && !paste && GetScrap(NULL, 'TEXT', &offset) > 0);
  enable(edit_menu, E_ALL, s != NULL);
}

static void about(void) {
  short hit;
  StandardAlert(kAlertNoteAlert, "\pTerminal",
                "\pWindows with the shell bash in them. File > New opens another session.", NULL, &hit);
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
      s->from = 0;
      s->to = ROWS * COLS;
      all_dirty(s);
    }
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
      menu(MenuKey((char)c));
    }
    return;
  }
  if (!s)
    return;
  deselect(s);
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
  s->dirty[s->row] = 1;
}

static int cell(Point p) {
  int r = (p.v - MARGIN) / height, c = (p.h - MARGIN + width / 2) / width;
  if (p.v < MARGIN)
    return 0;
  if (r >= ROWS)
    return ROWS * COLS;
  return r * COLS + (c < 0 ? 0 : c > COLS ? COLS : c);
}

static void track(struct session *s, Point where) {
  int anchor;
  SetPort((WindowPtr)&s->record);
  GlobalToLocal(&where);
  deselect(s);
  anchor = cell(where);
  do {
    int at;
    GetMouse(&where);
    at = cell(where);
    if ((at < anchor ? at : anchor) != s->from || (at < anchor ? anchor : at) != s->to) {
      s->from = at < anchor ? at : anchor;
      s->to = at < anchor ? anchor : at;
      all_dirty(s);
    }
    draw(s);
  } while (StillDown());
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
    else if (s)
      track(s, ev->where);
    break;
  }
}

static void activate(struct session *s, int on) {
  if (s) {
    s->active = on;
    s->dirty[s->row] = 1;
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
      all_dirty(session_of(w));
      draw(session_of(w));
    }
    EndUpdate(w);
    break;
  case activateEvt: activate(session_of((WindowPtr)ev->message), (ev->modifiers & activeFlag) != 0); break;
  case osEvt:
    if ((unsigned long)ev->message >> 24 == suspendResumeMessage) {
      activate(front(), ev->message & resumeFlag);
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

static pascal OSErr on_quit(const AppleEvent *ev, AppleEvent *reply, long ref) {
  (void)ev, (void)reply, (void)ref;
  quitting = 1;
  return noErr;
}

static void set_up(void) {
  FontInfo fi;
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
  AEInstallEventHandler(kCoreEventClass, kAEOpenApplication, NewAEEventHandlerUPP(on_open), 0, false);
  AEInstallEventHandler(kCoreEventClass, 'rapp', NewAEEventHandlerUPP(on_open), 0, false);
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
  DrawMenuBar();
  /* The size of a character, from a port that no window has yet */
  {
    GrafPort port;
    OpenPort(&port);
    TextFont(kFontIDMonaco);
    TextSize(9);
    GetFontInfo(&fi);
    ClosePort(&port);
    SetPort((GrafPtr)LMGetWMgrPort());
  }
  ascent = fi.ascent;
  height = fi.ascent + fi.descent + fi.leading;
  width = fi.widMax;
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
  unsigned long until;
  set_up();
  while (!quitting) {
    int busy = serve();
    struct session *s = front();
    if (s && s->active && TickCount() - blinked >= (unsigned long)GetCaretTime()) {
      blink = !blink;
      blinked = TickCount();
      s->dirty[s->row] = 1;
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
