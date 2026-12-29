/* "Install MacBash": the window that installs MacBash from its disk, one step on each page, as Apple's installers of the
   time do. It asks everything first, and then starts "sshd setup" (sshd/src/setup.rs), which copies, "ssh-keygen" and
   "sshd install". The disk (tools/install-disk.py) has the folder "MacBash Files" beside this program:

     about              the size of what is always installed
     Unix, Terminal     that
     sshd               the program that copies
     Packages/NAME/     a utility that may be chosen, with its file about
     License            optional: the text of the page Software License, a line for each paragraph
     ssh/               optional: the server's key, and keys that may log in, made for one Mac

   An about has the lines "title T", "size KILOBYTES", "about TEXT", "order N" and "program PATH" (it is installed when the
   Unix folder has that). */
#include <AppleEvents.h>
#include <Appearance.h>
#include <Controls.h>
#include <Dialogs.h>
#include <Events.h>
#include <Files.h>
#include <Folders.h>
#include <Fonts.h>
#include <Gestalt.h>
#include <Icons.h>
#include <Memory.h>
#include <Menus.h>
#include <Navigation.h>
#include <Quickdraw.h>
#include <Resources.h>
#include <Scrap.h>
#include <TextEdit.h>
#include <ToolUtils.h>
#include <Windows.h>
#include <ctype.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <macspawn.h>
#include <pwd.h>
#include <signal.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>
#include "../terminal/finder.h"
#include "../terminal/names.h"

extern char **environ;
char *__mac_folder_path(short vol, long dir, char *buf, size_t size);
const char *__mac_home_nth(int i);      /* the short names of the other users who have logged in at this Mac, or NULL */

int strcasecmp(const char *, const char *);     /* of <strings.h>, which some disks don't tell from the Toolbox's Strings.h */

#define FILES "MacBash Files"
#define NEW_SSHD FILES "/sshd"          /* the programs on the disk, before there are any on the Mac */
#define NEW_KEYGEN FILES "/Packages/ssh/usr/bin/ssh-keygen"
#define SSHD "/usr/lib/macbash/sshd"
#define KEYGEN "/usr/bin/ssh-keygen"

enum { WIDTH = 520, HEIGHT = 372, HEAD = 46, FOOT = 46, LEFT = 24, RIGHT = WIDTH - 24, TOP = HEAD + 14 };
enum { WELCOME, LICENSE, PLACE, PARTS, USER, SERVER, KEYS, USERS, READY, COPY, DONE, PAGES };
enum { ROOT_FOLDER = 2 };        /* the ID of a disk's top folder */
enum { M_APPLE = 128, M_FILE, M_EDIT };
enum { E_CUT = 3, E_COPY, E_PASTE, E_ALL = 7 };

static const char *const titles[PAGES] = {"Welcome", "Software License", "Select Destination", "Choose Utilities", "Your User Name", "SSH Server",
                                          "Your SSH Keys", "Other Users", "Ready to Install", "Installing", "MacBash Is Installed"};
static const char *const help[PAGES] = {
    "MacBash is a Unix shell with its tools for Mac OS 9. Nothing on this Mac changes until you click Install on the last page. Go Back takes you to an earlier page.",
    "MacBash is free software, and so are the programs that come with it. You may use, copy and change them, and give them away under the terms of their licenses. The texts of all of them are in the folder Unix:usr:share:licenses after the installation.",
    "The folder Unix has bin, etc, home and the other folders that Unix programs expect. You can move or rename it later: programs find it again.",
    "The shell, Terminal and about 100 basic utilities, such as ls, grep, sed, tar and zip, are always installed. A utility that is installed already stays when it is not checked, but is not updated. git needs ssh for servers that you log in to. sshd is the SSH server: it is an extra, and off until you turn it on.",
    "Programs use the name for your home folder, and ssh for logging in to other computers. It can have small letters, digits, - and _, and begins with a letter.",
    "With the server on, another computer can open a shell on this Mac (ssh) and copy files (sftp, scp). You get in with one of the allowed keys only, and not with a password.",
    "A key pair proves who you are to other computers and to GitHub. The private key stays on this Mac. The public key goes to the others.",
    "These users of Multiple Users can log in to this Mac over the network by their own name, for example ssh ann@address, and see their own files. Who is missing here has never logged in at this Mac. The private key is for the other computer: take it from the folder home:ann:.ssh.",
    "Click Install to begin, or Go Back to change something.",
    "",
    "Terminal is in the Applications folder. Its menu SSH turns the server on and off, and has your keys. Restart when you like: MacBash works without, unless this page says so."};

/* ---- what the user chose ---- */

#define PARTS_MOST 16
struct part {
  char name[32], title[64], about[200], program[64], needs[32];
  long size, order;             /* the size in KB */
  int extra;                    /* it is not checked at first */
  int on;
};
static struct part base, parts[PARTS_MOST];
static int part_count;

struct disk {
  short vref;
  Str255 name;
  int extended;
  unsigned long long space;
};
/* The other users of Multiple Users who have a home here. */
static struct user {
  char name[32], account[64];
  int has, on;                  /* a key that logs in here; and whether a pair is made for that */
} users[64];
static int user_count;
/* The folders Unix with a MacBash on the disks of this Mac, but for the one that programs use (choice.path). */
static struct copy {
  char path[1200];
  char version[32];
} copies[8];
static int copy_count, searched;
static char version[32], installed[32];         /* of the disk, and of the MacBash that is updated ("" from before there were versions) */
#define SERVER_WAS_ON "/usr/lib/macbash/server-was-on"
static int unfinished;                          /* that one was stopped on its way */
static struct disk disks[24];
static int disk_count;

static struct {
  int disk;                     /* in disks */
  long dir;                     /* the folder on it that gets the folder Unix */
  char path[1200];              /* the Unix folder, as programs write it */
  int update;                   /* there is one already */
  char user[32], was[32];
  int server;                   /* the check box */
  char allow[2048];             /* a public key that may log in */
  int keys;                     /* a KEYS_ */
  char pair[8192];
  int passwords;                /* other users may log in with theirs */
} choice;
enum { KEYS_KEEP, KEYS_MAKE, KEYS_PASTE, KEYS_NONE };

static int have_pair, prepared, server_was;     /* a key pair; keys on the disk; 1: the server is on, 0: off, -1: not there */
static int page, quitting, depth, front = 1;
static WindowPtr window;
static QDGlobals screen;
static char result[512], public_line[1024];
static int restart, copying;

/* ---- text ---- */

static void font(short number, short size, Style face) {
  TextFont(number);
  TextSize(size);
  TextFace(face);
}

static void small_font(void) { font(kFontIDGeneva, 10, normal); }
static void plain_font(void) { font(0, 12, normal); }

/* Draws text from the base line y, without erasing under it, and gives the base line after the last. */
static short say(short x, short y, short width, const char *words) {
  static char roman[2048];
  const char *text = roman;
  FontInfo f;
  short high;
  roman[mac_text(words, strlen(words), (unsigned char *)roman, sizeof roman - 1)] = 0;
  GetFontInfo(&f);
  high = (short)(f.ascent + f.descent + f.leading);
  while (*text) {
    int n = 0, cut = 0;
    while (text[n] && text[n] != '\n') {
      n++;
      if ((text[n] == ' ' || text[n] == '\n' || !text[n]) && TextWidth((Ptr)text, 0, (short)n) <= width)
        cut = n;
      else if (TextWidth((Ptr)text, 0, (short)n) > width)
        break;
    }
    if (!cut)
      cut = n > 1 ? n - (text[n] && text[n] != '\n') : n;     /* a word wider than the line */
    MoveTo(x, y);
    DrawText((Ptr)text, 0, (short)cut);
    text += cut;
    while (*text == ' ')
      text++;
    if (*text == '\n')
      text++;
    y = (short)(y + high);
  }
  return y;
}

/* A path as the Mac writes it: "Macintosh HD:Unix". */
static const char *mac_path(const char *path) {
  static char out[1200];
  int i;
  snprintf(out, sizeof out, "%s", *path == '/' ? path + 1 : path);
  for (i = 0; out[i]; i++)
    out[i] = out[i] == '/' ? ':' : out[i] == ':' ? '/' : out[i];
  return out;
}

static const char *megabytes(double kb) {
  static char out[4][32];
  static int at;
  char *s = out[at = (at + 1) % 4];
  if (kb < 1000)
    snprintf(s, 32, "%.0f KB", kb);
  else if (kb >= 1024 * 1024)
    snprintf(s, 32, "%.1f GB", kb / 1024 / 1024);
  else
    snprintf(s, 32, "%.0f MB", kb / 1024 < 1 ? 1.0 : kb / 1024);
  return s;
}

/* As in terminal/terminal.c. The buttons are action and other. Return is the one of the two that by_return names (0: none), and Escape the one
   that by_escape does. Tells if it was action. */
static int ask(AlertType kind, ConstStr255Param title, const char *text, ConstStr255Param action, ConstStr255Param other, short by_return, short by_escape) {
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
  how.defaultText = action ? (StringPtr)action : (StringPtr)kAlertDefaultOKText;
  how.cancelText = action ? (StringPtr)other : NULL;
  how.defaultButton = by_return;
  how.cancelButton = action ? by_escape : 0;
  how.position = kWindowDefaultPosition;
  InitCursor();
  StandardAlert(kind, (StringPtr)title, more, &how, &hit);
  return hit == kAlertStdAlertOKButton;
}

static int alert(AlertType kind, ConstStr255Param title, const char *text, ConstStr255Param action) {
  return ask(kind, title, text, action, (ConstStr255Param)kAlertDefaultCancelText, kAlertStdAlertOKButton, kAlertStdAlertCancelButton);
}

/* ---- programs ---- */

/* Starts a program whose output comes from the descriptor *from, and which reads input. 0, or an error. */
static int start(const char *program, char *args[], const char *input, pid_t *pid, int *from) {
  posix_spawn_file_actions_t a;
  int out[2], in[2], err;
  static char home[1200];
  char *env[] = {"PATH=/usr/bin", "TMPDIR=/tmp", home, NULL};
  struct passwd *user = getpwuid(getuid());
  snprintf(home, sizeof home, "HOME=%s", user ? user->pw_dir : "/");
  if (pipe(out) < 0)
    return errno;
  if (pipe(in) < 0) {
    err = errno;
    close(out[0]), close(out[1]);
    return err;
  }
  fcntl(out[0], F_SETFD, FD_CLOEXEC);
  fcntl(in[1], F_SETFD, FD_CLOEXEC);
  posix_spawn_file_actions_init(&a);
  posix_spawn_file_actions_adddup2(&a, in[0], 0);
  posix_spawn_file_actions_adddup2(&a, out[1], 1);
  posix_spawn_file_actions_adddup2(&a, out[1], 2);
  posix_spawn_file_actions_addclose(&a, in[0]);
  posix_spawn_file_actions_addclose(&a, out[1]);
  err = posix_spawn(pid, program, &a, NULL, args, env);
  posix_spawn_file_actions_destroy(&a);
  close(out[1]);
  close(in[0]);
  if (!err && input) {
    size_t left = strlen(input);
    ssize_t n;
    while (left && (n = write(in[1], input, left)) > 0)
      input += n, left -= (size_t)n;
  }
  close(in[1]);
  if (err)
    close(out[0]);
  else
    *from = out[0];
  return err;
}

static const char *last_line(char *text) {
  size_t n = strlen(text);
  char *last;
  while (n && text[n - 1] == '\n')
    text[--n] = 0;
  last = strrchr(text, '\n');
  last = last ? last + 1 : text;
  return !strncmp(last, "sshd: ", 6) ? last + 6 : !strncmp(last, "ssh-keygen: ", 12) ? last + 12 : last;
}

/* Runs a short program. said gets the last line of its output. Tells if it worked. */
static int run(const char *program, char *args[], const char *input, char *said, size_t size) {
  static char all[4096];
  size_t have = 0;
  int from, status = 0, err;
  ssize_t n;
  pid_t pid;
  CursHandle watch = GetCursor(watchCursor);
  if (watch)
    SetCursor(*watch);
  signal(SIGPIPE, SIG_IGN);
  err = start(program, args, input, &pid, &from);
  if (!err) {
    while ((n = read(from, all + have, sizeof all - 1 - have)) > 0 || (n < 0 && errno == EINTR))
      if (n > 0 && (have += (size_t)n) > sizeof all / 2) {
        memmove(all, all + have - 1024, 1024);
        have = 1024;
      }
    close(from);
    waitpid(pid, &status, 0);
  }
  InitCursor();
  all[have] = 0;
  if (err)
    snprintf(said, size, "A program does not start: %s", strerror(err));
  else
    snprintf(said, size, "%s", last_line(all));
  return !err && !status;
}

/* ---- the disk of the installer, and this Mac ---- */

static int read_file(const char *path, char *text, size_t size) {
  int f = open(path, O_RDONLY);
  size_t have = 0;
  ssize_t n;
  if (f < 0)
    return -1;
  while (have < size - 1 && (n = read(f, text + have, size - 1 - have)) > 0)
    have += (size_t)n;
  close(f);
  text[have] = 0;
  return (int)have;
}

static int read_about(const char *path, struct part *p) {
  static char text[4096];
  char *line, *end;
  if (read_file(path, text, sizeof text) < 0)
    return 0;
  for (line = text; *line; line = end) {
    end = line + strcspn(line, "\r\n");
    if (*end)
      *end++ = 0;
    if (!strncmp(line, "title ", 6))
      snprintf(p->title, sizeof p->title, "%s", line + 6);
    else if (!strncmp(line, "about ", 6))
      snprintf(p->about, sizeof p->about, "%s", line + 6);
    else if (!strncmp(line, "size ", 5))
      p->size = atol(line + 5);
    else if (!strncmp(line, "order ", 6))
      p->order = atol(line + 6);
    else if (!strncmp(line, "program ", 8))
      snprintf(p->program, sizeof p->program, "%s", line + 8);
    else if (!strncmp(line, "needs ", 6))
      snprintf(p->needs, sizeof p->needs, "%s", line + 6);
    else if (!strcmp(line, "extra"))
      p->extra = 1;
  }
  return 1;
}

static int by_order(const void *a, const void *b) {
  long x = ((const struct part *)a)->order, y = ((const struct part *)b)->order;
  return (x > y) - (x < y);
}

static void read_parts(void) {
  DIR *d = opendir(FILES "/Packages");
  struct dirent *e;
  char path[512];
  while (d && (e = readdir(d)) != NULL && part_count < PARTS_MOST) {
    struct part *p = &parts[part_count];
    if (e->d_name[0] == '.' || strlen(e->d_name) >= sizeof p->name)
      continue;
    memset(p, 0, sizeof *p);
    snprintf(path, sizeof path, "%s/%s/about", FILES "/Packages", e->d_name);
    if (!read_about(path, p))
      continue;
    strcpy(p->name, e->d_name);
    p->on = !p->extra;
    part_count++;
  }
  if (d)
    closedir(d);
  qsort(parts, (size_t)part_count, sizeof *parts, by_order);
}

static void read_disks(void) {
  HParamBlockRec pb;
  XVolumeParam x;
  short index, own = 0, system = 0;
  long dir;
  HGetVol(NULL, &own, &dir);
  FindFolder(kOnSystemDisk, kSystemFolderType, false, &system, &dir);
  for (index = 1; disk_count < 24; index++) {
    struct disk *d = &disks[disk_count];
    memset(&pb, 0, sizeof pb);
    pb.volumeParam.ioNamePtr = d->name;
    pb.volumeParam.ioVolIndex = index;
    if (PBHGetVInfoSync(&pb) != noErr)
      break;
    if (pb.volumeParam.ioVFSID || (pb.volumeParam.ioVAtrb & 0x8080))    /* another system's, or locked */
      continue;
    d->vref = pb.volumeParam.ioVRefNum;
    if (d->vref == own && d->vref != system)
      continue;
    memset(&x, 0, sizeof x);
    x.ioVRefNum = d->vref;
    if (PBXGetVolInfoSync(&x) != noErr)
      continue;
    d->extended = x.ioVSigWord == 0x482B;       /* H+ */
    d->space = x.ioVFreeBytes / 1024;
    if (d->vref == system)
      choice.disk = disk_count;
    disk_count++;
  }
}

static void set_path(void) {
  if (choice.update)
    return;
  if (!__mac_folder_path(disks[choice.disk].vref, choice.dir, choice.path, sizeof choice.path - 6)) {
    choice.path[0] = '/';
    __mac_posix_name(disks[choice.disk].name, choice.path + 1, sizeof choice.path - 7);
  }
  if (choice.path[strlen(choice.path) - 1] != '/')
    strcat(choice.path, "/");
  strcat(choice.path, "Unix");
}

/* The Finder opens text files of the folder Unix with Terminal from now on. It has another name when another program
   had that one (sshd's setup.rs). */
static void tell_about_terminal(void) {
  static const unsigned char *const names[] = {(const unsigned char *)"\pMacBash Terminal", (const unsigned char *)"\pTerminal"};
  int i;
  for (i = 0; i < 2; i++) {
    FSSpec file;
    FInfo info;
    short volume;
    long id;
    if (FindFolder(kOnSystemDisk, 'apps', kDontCreateFolder, &volume, &id) == noErr && FSMakeFSSpec(volume, id, names[i], &file) == noErr &&
        FSpGetFInfo(&file, &info) == noErr && info.fdCreator == 'bTrm') {
      tell_finder(file.vRefNum, file.parID, file.name, 1);
      return;
    }
  }
}

static int in_folder(OSType folder, ConstStr255Param name) {
  FSSpec file;
  short volume;
  long id;
  return FindFolder(kOnSystemDisk, folder, kDontCreateFolder, &volume, &id) == noErr && FSMakeFSSpec(volume, id, name, &file) == noErr;
}

static int good_name(const char *s) {
  size_t n = strlen(s);
  return n && n < 32 && (islower((unsigned char)*s) || *s == '_') && strspn(s, "abcdefghijklmnopqrstuvwxyz0123456789-_") == n;
}

/* The first name of the Mac's owner, from the control panel File Sharing. */
static void owner_name(void) {
  StringHandle h = GetString(-16096);
  int i, n = 0;
  for (i = 1; h && i <= (*h)[0] && n < 31; i++) {
    unsigned char c = (*h)[i];
    if (c == ' ' && n)
      break;
    if (c < 0x80 && (isalpha(c) || (n && isdigit(c))))
      choice.user[n++] = (char)tolower(c);
  }
  choice.user[n] = 0;
  if (!n)
    strcpy(choice.user, "mac");
}

/* Whether Multiple Users is on: giIsOn in Apple's MultiUserGestalt. */
static int has_users(void) {
  long h;
  short on;
  if (Gestalt('mfdr', &h) != noErr || !h)
    return 0;
  memcpy(&on, *(Handle)h + 188, sizeof on);
  return on != 0;
}

static void read_users(void) {
  static char text[4096];
  const char *name;
  char path[128];
  int i;
  for (i = 0; has_users() && i < 64 && (name = __mac_home_nth(i)) != NULL; i++) {
    const char *full;
    snprintf(users[i].name, sizeof users[i].name, "%s", name);
    full = mac_user_account(users[i].name);
    snprintf(users[i].account, sizeof users[i].account, "%s", full ? full : "");
    snprintf(path, sizeof path, "/home/%s/.ssh/authorized_keys", users[i].name);
    users[i].has = read_file(path, text, sizeof text) > 0 && strstr(text, "ssh-ed25519 ");
    users[i].on = !users[i].has;
  }
  user_count = i;
}

/* The version of the MacBash in a folder Unix: the first line of a file (sshd's record.rs). Tells if there is a MacBash. */
static int read_version(const char *root, char *to, size_t size, int *stopped_there) {
  char path[1300], text[200];
  to[0] = 0;
  snprintf(path, sizeof path, "%s/usr/lib/macbash/version", root);
  if (read_file(path, text, sizeof text) > 0) {
    if (stopped_there)
      *stopped_there = strstr(text, "incomplete") != NULL;
    snprintf(to, size, "%.*s", (int)strcspn(text, "\r\n"), text);
    return 1;
  }
  snprintf(path, sizeof path, "%s/usr/bin/bash", root);
  return access(path, F_OK) == 0;
}

/* Below 0 when version a is older than b: number by number, and 1.0-beta is older than 1.0. */
static int compare(const char *a, const char *b) {
  while (isdigit((unsigned char)*a) || isdigit((unsigned char)*b)) {
    long x = strtol(a, (char **)&a, 10), y = strtol(b, (char **)&b, 10);
    if (x != y)
      return x < y ? -1 : 1;
    a += *a == '.', b += *b == '.';
  }
  return !*a || !*b ? (*b != 0) - (*a != 0) : strcmp(a, b);
}

/* Looks for other copies in all folders of the disks: for a folder "macbash" whose path is .../usr/lib/macbash. */
static void find_copies(void) {
  /* CSParam, which the headers here do not have */
  static struct search {
    char head[24];
    FSSpec *match;
    long most, count, bits;
    CInfoPBPtr first, second;
    long time;
    struct { long start; short own[6]; } at;
    Ptr buffer;
    long size;
  } pb;
  static FSSpec found[20];
  static CInfoPBRec one, two;
  static const char tail[] = "/usr/lib/macbash";
  static char path[1200];
  unsigned long limit;
  int i, k;
  OSErr err;
  if (searched)
    return;
  searched = 1;
  SetCursor(*GetCursor(watchCursor));
  for (i = 0; i < disk_count; i++) {
    memset(&pb, 0, sizeof pb), memset(&one, 0, sizeof one), memset(&two, 0, sizeof two);
    ((HParmBlkPtr)&pb)->ioParam.ioVRefNum = disks[i].vref;
    pb.match = found, pb.most = 20, pb.bits = 2 + 4;    /* the whole name, and the attributes: a folder */
    pb.first = &one, pb.second = &two, pb.time = 500;
    one.dirInfo.ioNamePtr = (StringPtr)"\pmacbash";
    one.dirInfo.ioFlAttrib = two.dirInfo.ioFlAttrib = 0x10;
    pb.size = 32768;
    pb.buffer = NewPtr(pb.size);
    if (!pb.buffer)
      pb.size = 0;
    limit = TickCount() + 60 * 20;      /* a disk that takes longer is left */
    do {
      err = PBCatSearchSync((ParmBlkPtr)&pb);
      for (k = 0; (err == noErr || err == eofErr) && k < pb.count && copy_count < 8; k++) {
        size_t n;
        char above[1300];
        CInfoPBRec folder;
        memset(&folder, 0, sizeof folder);
        folder.dirInfo.ioNamePtr = found[k].name;
        folder.dirInfo.ioVRefNum = disks[i].vref;
        folder.dirInfo.ioDrDirID = found[k].parID;
        if (PBGetCatInfoSync(&folder) != noErr || !__mac_folder_path(disks[i].vref, folder.dirInfo.ioDrDirID, path, sizeof path))
          continue;
        n = strlen(path);
        if (n && path[n - 1] == '/')
          path[--n] = 0;
        if (n < sizeof tail || strcasecmp(path + n - (sizeof tail - 1), tail) || strstr(path, "/Trash/"))
          continue;
        path[n - (sizeof tail - 1)] = 0;
        snprintf(above, sizeof above, "%s/../Packages", path);  /* the files of an installer */
        if ((choice.update && !strcasecmp(path, choice.path)) || access(above, F_OK) == 0)
          continue;
        if (read_version(path, copies[copy_count].version, sizeof copies->version, NULL))
          strcpy(copies[copy_count++].path, path);
      }
      SystemTask();
    } while (err == noErr && TickCount() < limit);
    if (pb.buffer)
      DisposePtr(pb.buffer);
  }
  /* The newest first: that is the one to go on with. */
  for (i = 1; i < copy_count; i++)
    for (k = i; k && compare(copies[k - 1].version, copies[k].version) < 0; k--) {
      static struct copy c;
      c = copies[k], copies[k] = copies[k - 1], copies[k - 1] = c;
    }
  InitCursor();
}

static void look_around(void) {
  const char *root = mac_unix_root();
  struct passwd *user;
  char path[1300];
  int i;
  if (read_file(FILES "/version", version, sizeof version) > 0)
    version[strcspn(version, "\r\n")] = 0;
  if (!base.size) {
    read_about(FILES "/about", &base);
    read_parts();
    read_disks();
  }
  choice.dir = ROOT_FOLDER;
  if (root)
    choice.update = read_version(root, installed, sizeof installed, &unfinished);
  if (choice.update) {
    /* What is installed is updated. */
    for (i = 0; i < part_count; i++) {
      snprintf(path, sizeof path, "%s/%s", root, parts[i].program);
      parts[i].on = access(path, F_OK) == 0;
    }
    snprintf(choice.path, sizeof choice.path, "%s", root);
    for (i = 0; i < disk_count; i++) {
      size_t n = disks[i].name[0];
      if (!strncmp(root + 1, (char *)disks[i].name + 1, n) && (root[n + 1] == '/' || !root[n + 1]))
        choice.disk = i;
    }
    user = getpwuid(getuid());
    snprintf(choice.user, sizeof choice.user, "%s", user ? user->pw_name : "mac");
    if (user) {
      snprintf(path, sizeof path, "%s/.ssh/id_ed25519", user->pw_dir);
      have_pair = access(path, F_OK) == 0;
    }
  } else {
    owner_name();
  }
  strcpy(choice.was, choice.user);
  set_path();
  prepared = access(FILES "/ssh/authorized_keys", F_OK) == 0;
  for (i = 0; prepared && i < part_count; i++)
    parts[i].on |= !strcmp(parts[i].name, "sshd") || !strcmp(parts[i].name, "ssh");
  server_was = in_folder('extn', "\pSSH Server") ? 1 : in_folder('extD', "\pSSH Server") ? 0 : -1;
  if (access(SERVER_WAS_ON, F_OK) == 0)         /* an update turned it off, and never came to its end */
    server_was = 1;
  choice.server = server_was == 1 || (prepared && server_was < 0);
  choice.keys = have_pair ? KEYS_KEEP : KEYS_MAKE;
  read_users();
  choice.passwords = 1;
  if (server_was >= 0 && user_count) {
    char *ask[] = {"sshd", "passwords", NULL};
    char said[80];
    choice.passwords = !(run(NEW_SSHD, ask, NULL, said, sizeof said) && !strcmp(said, "off"));
  }
}

/* Whether another user of Multiple Users than the owner of the Mac is logged in. */
static int other_user(void) {
  short volume;
  long id;
  return FindFolder(kOnSystemDisk, 'cusr', kDontCreateFolder, &volume, &id) == noErr;
}

static double needed(void) {
  double kb = (double)base.size;
  int i;
  for (i = 0; i < part_count; i++)
    if (parts[i].on)
      kb += (double)parts[i].size;
  return kb;
}

static int has(const char *name) {
  int i;
  for (i = 0; i < part_count; i++)
    if (!strcmp(parts[i].name, name))
      return parts[i].on;
  return 0;
}

/* After part i got its other state: what it needs comes with it, and what needs it goes with it. */
static void with_needs(int i) {
  int k;
  for (k = 0; k < part_count; k++) {
    if (parts[i].on && !strcmp(parts[i].needs, parts[k].name))
      parts[k].on = 1;
    if (!parts[i].on && !strcmp(parts[k].needs, parts[i].name))
      parts[k].on = 0;
  }
}

/* ---- the window ---- */

enum { C_BACK = 1, C_NEXT, C_DISK, C_FOLDER, C_SERVER, C_FILE, C_COPY, C_ALL, C_NO, C_RESTART, C_PASSWORDS, C_KEYS = 40 };
#define CONTROLS 16
static struct { ControlHandle handle; int id; } controls[CONTROLS];
static int control_count;
static ControlHandle bar;       /* of the page Installing */
static char now[200];           /* what it does */
static struct {
  TEHandle text;                /* NULL: this page has none */
  Rect box;
  char *to;
  size_t size;
} field;
static const Rect question = {12, WIDTH - 40, 34, WIDTH - 18};

static void on_white(void) {
  SetPort(window);
  NormalizeThemeDrawingState();
  if (page == USER)
    plain_font();
  else
    font(kFontIDMonaco, 9, normal);
}

static void on_gray(void) {
  SetPort(window);
  NormalizeThemeDrawingState();
  SetThemeWindowBackground(window, kThemeBrushDialogBackgroundActive, false);
}

static void color(int rgb) {
  RGBColor c;
  c.red = (unsigned short)((rgb >> 16 & 255) * 257);
  c.green = (unsigned short)((rgb >> 8 & 255) * 257);
  c.blue = (unsigned short)((rgb & 255) * 257);
  RGBForeColor(&c);
}

static void rectangle(short left, short top, short right, short bottom) {
  Rect r;
  SetRect(&r, left, top, right, bottom);
  PaintRect(&r);
}

static void draw_question(int pressed) {
  color(pressed ? 0x666699 : 0xEEEEEE);
  PaintOval(&question);
  color(0x333366);
  FrameOval(&question);
  if (pressed)
    color(0xFFFFFF);
  font(0, 14, bold);
  MoveTo((short)(question.left + 7), (short)(question.bottom - 6));
  DrawChar('?');
}

static void draw_head(void) {
  Rect r;
  int y;
  if (depth > 8)
    for (y = 0; y < HEAD - 1; y++) {
      int c = 0xE8 - y * 0x30 / HEAD;
      color(c << 16 | c << 8 | (0xFF - y / 4));
      rectangle(0, (short)y, WIDTH, (short)(y + 1));
    }
  else
    color(0xCCCCFF), rectangle(0, 0, WIDTH, HEAD - 1);
  color(0x666699);
  rectangle(0, HEAD - 1, WIDTH, HEAD);
  SetRect(&r, 12, 7, 44, 39);
  PlotIconID(&r, kAlignNone, kTransformNone, 128);
  color(0x000000);
  font(0, 18, normal);
  MoveTo(56, 30);
  DrawText((Ptr)titles[page], 0, (short)strlen(titles[page]));
  if (help[page][0])
    draw_question(0);
}

static void draw_welcome(void) {
  static const char *const steps[] = {"Select a place for the Unix folder", "Choose the utilities that you want", "Choose your user name",
                                      "Set up your keys"};
  char line[300];
  short times, y;
  int i;
  color(depth > 8 ? 0xE6EEFF : 0xFFFFFF);
  rectangle(0, HEAD, WIDTH, HEIGHT - FOOT);
  if (depth > 8) {
    color(0xD6E2FA);
    font(kFontIDMonaco, 240, bold);
    MoveTo(210, 300);
    DrawText("$_", 0, 2);
  }
  color(0x000000);
  plain_font();
  if (choice.update)
    snprintf(line, sizeof line, "%s%s is on this Mac. This program %s it %s %s. Your files and settings stay.", unfinished ? "An unfinished MacBash " : installed[0] ? "MacBash " : "An early MacBash",
             installed, !strcmp(installed, version) ? "installs" : compare(version, installed) < 0 ? "changes" : "updates", !strcmp(installed, version) ? "again:" : "to", version);
  else
    snprintf(line, sizeof line, "This program installs MacBash %s: the shell bash, Terminal, and the Unix tools that programmers use, for Mac OS 9.", version);
  y = say(LEFT, TOP + 14, RIGHT - LEFT, line);
  y = (short)(y + 8);
  y = say(LEFT, y, RIGHT - LEFT, "There are four steps:");
  GetFNum("\pTimes", &times);
  for (i = 0; i < 4; i++) {
    char n[4] = {(char)('1' + i), '.', 0, 0};
    y = (short)(y + 34);
    color(0x333399);
    font(times, 36, bold | italic);
    MoveTo(LEFT + 20, y);
    DrawText(n, 0, 2);
    color(0x000000);
    plain_font();
    MoveTo(LEFT + 66, (short)(y - 5));
    DrawText((Ptr)steps[i], 0, (short)strlen(steps[i]));
  }
  say(LEFT, HEIGHT - FOOT - 14, RIGHT - LEFT, "Click Continue to begin the first step.");
}

static void group(short top, short bottom) {
  Rect r;
  SetRect(&r, LEFT, top, RIGHT, bottom);
  DrawThemePrimaryGroup(&r, front ? kThemeStateActive : kThemeStateDisabled);
}

static void line_of(short y, const char *name, const char *value) {
  small_font();
  MoveTo((short)(LEFT + 190 - TextWidth((Ptr)name, 0, (short)strlen(name))), y);
  DrawText((Ptr)name, 0, (short)strlen(name));
  TextFace(bold);
  say(LEFT + 198, y, RIGHT - LEFT - 206, value);
}

static void draw_place(void) {
  const struct disk *d = &disks[choice.disk];
  plain_font();
  say(LEFT, TOP + 12, RIGHT - LEFT, choice.update ? "MacBash is on this Mac already. The new version goes where it is." : "Choose a disk for the folder Unix, then click Continue.");
  group(TOP + 28, TOP + 162);
  MoveTo(LEFT + 14, TOP + 54);
  DrawText("Destination Disk:", 0, 17);
  line_of(TOP + 88, "The Unix folder:", mac_path(choice.path));
  line_of(TOP + 116, "Format of the disk:", d->extended ? "Mac OS Extended" : "Mac OS Standard");
  line_of(TOP + 132, "Available disk space:", megabytes((double)d->space));
  line_of(TOP + 148, "Disk space required:", megabytes(needed()));
  small_font();
  say(LEFT, TOP + 184, RIGHT - LEFT,
      choice.update ? "Your home folder, the settings in etc, and programs that you added stay as they are. A program of MacBash's that you changed goes to the folder var:backup."
      : d->extended ? "Unix programs see this folder as /. Terminal goes to the Applications folder of the startup disk."
                    : "This disk has the older format Mac OS Standard, with names of up to 31 characters. Compilers need Mac OS Extended.");
}

/* The license: a text that scrolls. */
static TEHandle license;        /* on its page only */
static ControlHandle license_bar;
static const Rect license_box = {TOP + 26, LEFT, HEIGHT - FOOT - 12, RIGHT - 16};

/* The text on the disk, for TextEdit, or NULL. */
static char *license_text(void) {
  static char text[32000], roman[32000];
  long i, n;
  if (roman[0])
    return roman;
  n = read_file(FILES "/License", text, sizeof text);
  if (n <= 0)
    return NULL;
  n = (long)mac_text(text, (size_t)n, (unsigned char *)roman, sizeof roman - 1);
  roman[n] = 0;
  for (i = 0; i < n; i++)
    if (roman[i] == '\n')
      roman[i] = '\r';
  return roman;
}

static int license_rows(void) { return (license_box.bottom - license_box.top - 6) / (*license)->lineHeight; }

/* Scrolls the license so that line top is the first that shows. */
static void scroll_license(int top) {
  int most = (*license)->nLines - license_rows(), now = ((*license)->viewRect.top - (*license)->destRect.top) / (*license)->lineHeight;
  top = top > most ? most : top;
  top = top < 0 ? 0 : top;
  if (top == now)
    return;
  NormalizeThemeDrawingState();
  TEScroll(0, (short)((now - top) * (*license)->lineHeight), license);
  on_gray();
}

static pascal void license_action(ControlHandle c, short part) {
  int page_of = license_rows() - 1, at = GetControlValue(c);
  int by = part == kControlUpButtonPart ? -1 : part == kControlDownButtonPart ? 1 : part == kControlPageUpPart ? -page_of : part == kControlPageDownPart ? page_of : 0;
  if (by)
    SetControlValue(c, (short)(at + by));       /* it stays within its ends */
  scroll_license(GetControlValue(c));
}

static int license_key(char c) {
  int part = c == 30 ? kControlUpButtonPart : c == 31 ? kControlDownButtonPart : c == 11 ? kControlPageUpPart : c == 12 || c == ' ' ? kControlPageDownPart : 0;
  if (c == 1 || c == 4)
    SetControlValue(license_bar, c == 1 ? 0 : GetControlMaximum(license_bar));
  else if (!part)
    return 0;
  license_action(license_bar, (short)part);
  return 1;
}

static void draw_license(void) {
  Rect r = license_box;
  plain_font();
  say(LEFT, TOP + 12, RIGHT - LEFT, "MacBash is free software. Read its license, then click Continue.");
  r.right = RIGHT;
  DrawThemeListBoxFrame(&r, front ? kThemeStateActive : kThemeStateInactive);
  if (!license)
    return;
  NormalizeThemeDrawingState();
  EraseRect(&license_box);
  TEUpdate(&license_box, license);
  on_gray();
}

static void open_license(void) {
  Rect r = license_box;
  const char *text = license_text();
  int lines;
  InsetRect(&r, 5, 3);
  NormalizeThemeDrawingState();
  small_font();
  license = TENew(&r, &r);
  if (license && text)
    TESetText((Ptr)text, (long)strlen(text), license);
  on_gray();
  lines = license ? (*license)->nLines - license_rows() : 0;
  if (license)
    (*license)->viewRect.bottom = (short)((*license)->viewRect.top + license_rows() * (*license)->lineHeight);       /* no half line */
  license_bar = NewControl(window, &(Rect){license_box.top, RIGHT - 16, license_box.bottom, RIGHT}, "\p", false, 0, 0, (short)(lines > 0 ? lines : 0), kControlScrollBarLiveProc, 0);
  if (license)
    SetControlViewSize(license_bar, license_rows());
}

/* The utilities are a list that scrolls. Its first row is what is always installed. The other users are such a list too. */
enum { ROW = 19, LIST = TOP + 26 };
#define ROWS (page == USERS ? 5 : 9)
#define LAST (page == USERS ? user_count - 1 : part_count)       /* its last row */
static int list_top, list_at;
static ControlHandle list_bar;

/* The check box of row i, or NULL for the row that has to stay. */
static int *checked(int i) { return page == USERS ? &users[i].on : i ? &parts[i - 1].on : NULL; }

static void draw_row(int i) {
  const struct part *p = page == PARTS && i && i <= part_count ? &parts[i - 1] : &base;
  const char *title = page == USERS ? users[i <= LAST ? i : 0].name : p->title;
  const char *about = page == USERS ? users[i <= LAST ? i : 0].account : i ? p->about : "the shell, Terminal and about 100 utilities (always installed)";
  const char *size = page == USERS ? (users[i <= LAST ? i : 0].has ? "has a key already" : "") : megabytes((double)p->size);
  int stays = page == PARTS && !i;
  ThemeButtonDrawInfo box = {kThemeStateActive, kThemeButtonOn, kThemeAdornmentNone};
  short y = (short)(LIST + (i - list_top) * ROW);
  Rect r;
  if (i < list_top || i >= list_top + ROWS)
    return;
  NormalizeThemeDrawingState();
  color(i <= LAST && i == list_at ? 0xCCCCFF : 0xFFFFFF);
  rectangle(LEFT, y, RIGHT - 16, (short)(y + ROW));
  if (i > LAST)
    return;
  color(0x000000);
  if (stays || !front)
    box.state = kThemeStateInactive;
  if (!stays && !*checked(i))
    box.value = kThemeButtonOff;
  SetRect(&r, LEFT + 6, (short)(y + 1), LEFT + 22, (short)(y + 17));
  DrawThemeButton(&r, kThemeCheckBox, &box, NULL, NULL, NULL, 0);
  NormalizeThemeDrawingState();
  color(stays ? 0x777777 : 0x000000);
  plain_font();
  MoveTo(LEFT + 28, (short)(y + 14));
  DrawText((Ptr)title, 0, (short)strlen(title));
  small_font();
  MoveTo((short)(LEFT + (page == USERS ? 190 : 96)), (short)(y + 13));
  DrawText((Ptr)about, 0, (short)strlen(about));
  MoveTo((short)(RIGHT - 24 - TextWidth((Ptr)size, 0, (short)strlen(size))), (short)(y + 13));
  DrawText((Ptr)size, 0, (short)strlen(size));
}

static void draw_list(void) {
  int i;
  for (i = 0; i < ROWS; i++)
    draw_row(list_top + i);
  on_gray();
}

static void draw_space(void) {
  char line[200];
  Rect r;
  on_gray();
  SetRect(&r, LEFT + 196, TOP + 212, RIGHT + 4, TOP + 244);
  EraseRect(&r);
  small_font();
  snprintf(line, sizeof line, "Disk space required: %s\nAvailable on %.*s: %s", megabytes(needed()), disks[choice.disk].name[0],
           (char *)disks[choice.disk].name + 1, megabytes((double)disks[choice.disk].space));
  say(LEFT + 200, TOP + 223, RIGHT - LEFT - 200, line);
}

static void draw_list_in_frame(void) {
  Rect r;
  SetRect(&r, LEFT, LIST, RIGHT, (short)(LIST + ROWS * ROW));
  DrawThemeListBoxFrame(&r, front ? kThemeStateActive : kThemeStateInactive);
  draw_list();
}

static void draw_parts(void) {
  plain_font();
  say(LEFT, TOP + 12, RIGHT - LEFT, "Check the utilities that you want, then click Continue.");
  draw_space();
  draw_list_in_frame();
}

static void draw_users(void) {
  char line[400];
  plain_font();
  say(LEFT, TOP + 12, RIGHT - LEFT, "Check who gets a key pair to log in to this Mac with:");
  small_font();
  say(LEFT, TOP + 138, RIGHT - LEFT,
      "The private key is for the other computer. It is put into the folder .ssh in the user's home folder. A pair that is there already is used.");
  snprintf(line, sizeof line, "It is the password for this Mac in the control panel Multiple Users, where capital letters make no difference. Who has none there needs a key, and so do you, %s, as the owner.", choice.user);
  say(LEFT + 18, TOP + 204, RIGHT - LEFT - 18, line);
  draw_list_in_frame();
}

/* Scrolls the list so that row top is its first. */
static void scroll_list(int top) {
  int most = LAST + 1 - ROWS;
  if (top > most)
    top = most;
  if (top < 0)
    top = 0;
  if (top == list_top)
    return;
  list_top = top;
  draw_list();
}

static pascal void scroll_action(ControlHandle c, short part) {
  int by = part == kControlUpButtonPart ? -1 : part == kControlDownButtonPart ? 1 : part == kControlPageUpPart ? 1 - ROWS : part == kControlPageDownPart ? ROWS - 1 : 0;
  scroll_list(part == kControlIndicatorPart ? GetControlValue(c) : list_top + by);
  if (by)
    SetControlValue(c, (short)list_top);
}

/* Row i gets the selection, and with toggle also the other state. */
static void select_row(int i, int toggle) {
  int was = list_at;
  if (i < 0 || i > LAST)
    return;
  list_at = i;
  draw_row(was);
  if (toggle && checked(i)) {
    *checked(i) ^= 1;
    if (page == PARTS && i)
      with_needs(i - 1), draw_list();
  }
  draw_row(i);
  if (i < list_top || i >= list_top + ROWS) {
    scroll_list(i < list_top ? i : i - ROWS + 1);
    SetControlValue(list_bar, (short)list_top);
  }
  if (toggle && page == PARTS)
    draw_space();
  on_gray();
}

/* A key for the list. Tells if it was one. */
static int list_key(char c) {
  int to = c == 30 ? list_at - 1 : c == 31 ? list_at + 1 : c == 1 ? 0 : c == 4 ? LAST : c == 11 ? list_at - ROWS + 1 : c == 12 ? list_at + ROWS - 1 : -1;
  if (c == ' ')
    select_row(list_at, 1);
  else if (c == 30 || c == 31 || c == 1 || c == 4 || c == 11 || c == 12)
    select_row(to < 0 ? 0 : to > LAST ? LAST : to, 0);
  else
    return 0;
  return 1;
}

static void draw_user(void) {
  char line[128];
  Rect r;
  plain_font();
  say(LEFT, TOP + 12, RIGHT - LEFT, "Choose a short name for yourself, then click Continue.");
  group(TOP + 28, TOP + 112);
  MoveTo(LEFT + 14, TOP + 58);
  DrawText("User Name:", 0, 10);
  SetRect(&r, LEFT + 14, TOP + 78, RIGHT - 10, TOP + 100);
  snprintf(line, sizeof line, "Your home folder: Unix:home:%s", choice.user);
  EraseRect(&r);
  small_font();
  say(LEFT + 14, TOP + 92, RIGHT - LEFT - 28, line);
  say(LEFT, TOP + 136, RIGHT - LEFT,
      choice.update ? "With another name, your home folder gets that name and keeps everything in it.\nSmall letters, digits, - and _ are possible."
                    : "Small letters, digits, - and _ are possible.");
  if (has_users())
    say(LEFT, TOP + 176, RIGHT - LEFT,
        "Multiple Users is on. This name is yours, as the owner of this Mac. Each other user gets a home folder of their own, in their Documents folder, when they first use it.");
}

static void draw_server(void) {
  small_font();
  say(LEFT + 18, TOP + 38, RIGHT - LEFT - 18,
      "Other computers can then open a shell on this Mac and copy files to it and from it. The server starts with the Mac, and needs a network with TCP/IP.");
  plain_font();
  say(LEFT, TOP + 92, RIGHT - LEFT, "Public key of a computer that may log in:");
  small_font();
  say(LEFT, TOP + 196, RIGHT - LEFT,
      prepared ? "This disk has a key prepared for this Mac, which is allowed too. You can leave the field empty."
               : "Paste it here, or choose the file: on the other computer it is .ssh/id_ed25519.pub. You can leave this empty and use Allow Public Key in Terminal's menu SSH later.");
}

static void draw_keys(void) {
  plain_font();
  say(LEFT, TOP + 12, RIGHT - LEFT, "With a key pair you can log in to other computers and to GitHub from this Mac.");
  small_font();
  if (field.text)
    say(LEFT, TOP + 246, RIGHT - LEFT - 120, "Paste the private key (its file has no .pub), or choose the file.");
  else
    say(LEFT, TOP + 138, RIGHT - LEFT,
        choice.keys == KEYS_MAKE && have_pair ? "The old pair stays in the folder .ssh as id_ed25519.old, but is not used any more."
        : choice.keys == KEYS_MAKE            ? "The last page shows the public key, to give to other computers."
        : choice.keys == KEYS_NONE            ? "Terminal's menu SSH has the same choices later."
                                              : "");
}

static void draw_ready(void) {
  char line[600];
  int i, n = 0, all = 1, down = 0;
  static const char *const keys[] = {"Your key pair stays.", "A new key pair is made.", "The pair from the other computer is installed.", "No key pair."};
  plain_font();
  if (choice.update && installed[0] && strcmp(installed, version))
    snprintf(line, sizeof line, "Click Install to replace MacBash %s with %s.", installed, version);
  else
    snprintf(line, sizeof line, "Click Install to %s MacBash%s %s%s.", choice.update && !installed[0] ? "update" : "install", choice.update && !installed[0] ? " to" : "", version,
             choice.update && installed[0] ? " again" : "");
  say(LEFT, TOP + 12, RIGHT - LEFT, line);
  group(TOP + 28, TOP + 206);
  line_of(TOP + 50, "The Unix folder:", mac_path(choice.path));
  line_of(TOP + 80, "Terminal:", "in the Applications folder");
  line_of(TOP + 98, "User name:", choice.user);
  line_of(TOP + 116, "SSH server:", !has("sshd") ? "not installed" : choice.server ? "on" : "off");
  if (has("ssh")) {
    int pairs = 0;
    for (i = 0; i < user_count; i++)
      pairs += users[i].on;
    line_of(TOP + 134, "SSH keys:", keys[choice.keys]);
    if (user_count && has("sshd")) {
      snprintf(line, sizeof line, !pairs ? choice.passwords ? "They log in with a key or their Mac password." : "They log in with a key." : pairs == 1 ? "%d gets a key pair to log in with." : "%d get a key pair each to log in with.", pairs);
      line_of(TOP + 152, "Other users:", line);
      down = 18;
    }
  }
  for (i = 0; i < part_count; i++) {
    if (parts[i].extra)
      continue;
    if (parts[i].on)
      n += snprintf(line + n, sizeof line - (size_t)n, "%s%s", n ? ", " : "", parts[i].title);
    all &= parts[i].on;
  }
  line_of((short)(TOP + 156 + down), "Utilities:", all ? "all" : n ? line : "the basic ones");
  small_font();
  snprintf(line, sizeof line, "%s of files are copied.", megabytes(needed()));
  say(LEFT, TOP + 228, RIGHT - LEFT, line);
}

static void draw_now(void) {
  Rect r;
  SetRect(&r, LEFT + 12, TOP + 92, RIGHT - 12, TOP + 124);
  on_gray();
  EraseRect(&r);
  small_font();
  say(LEFT + 14, TOP + 104, RIGHT - LEFT - 28, now);
}

static void draw_copy(void) {
  plain_font();
  say(LEFT, TOP + 12, RIGHT - LEFT, "MacBash is being installed. You can use other programs meanwhile.");
  group(TOP + 36, TOP + 132);
  draw_now();
}

static void draw_done(void) {
  char line[700];
  short y;
  plain_font();
  y = say(LEFT, TOP + 12, RIGHT - LEFT, restart ? "Restart this Mac to finish: programs that were open during the update are still the old ones." : "MacBash is ready. Terminal is in the Applications folder.");
  small_font();
  snprintf(line, sizeof line, "Unix folder: %s\nHome folder: %s:home:%s", mac_path(choice.path), mac_path(choice.path), choice.user);
  y = say(LEFT, (short)(y + 10), RIGHT - LEFT, line);
  if (result[0])
    y = say(LEFT, (short)(y + 10), RIGHT - LEFT, result);
  if (has_users())
    y = say(LEFT, (short)(y + 10), RIGHT - LEFT,
            "Other users of this Mac can use MacBash too. For a limited user, check Terminal in the control panel Multiple Users.");
  if (public_line[0]) {
    plain_font();
    say(LEFT, TOP + 158, RIGHT - LEFT, "Your public key:");
    font(kFontIDMonaco, 9, normal);
    say(LEFT, TOP + 176, RIGHT - LEFT - 4, public_line);
  }
}

static void draw_page(void) {
  static void (*const bodies[PAGES])(void) = {draw_welcome, draw_license, draw_place, draw_parts, draw_user, draw_server, draw_keys, draw_users, draw_ready, draw_copy, draw_done};
  Rect r;
  on_gray();
  SetRect(&r, 0, HEAD, WIDTH, HEIGHT);
  EraseRect(&r);
  NormalizeThemeDrawingState();
  draw_head();
  if (page == WELCOME)
    draw_welcome();
  on_gray();
  color(0x000000);
  if (page != WELCOME)
    bodies[page]();
  on_gray();
  SetRect(&r, 0, HEIGHT - FOOT, WIDTH, HEIGHT - FOOT + 2);
  DrawThemeSeparator(&r, kThemeStateActive);
  if (field.text) {
    DrawThemeEditTextFrame(&field.box, kThemeStateActive);
    DrawThemeFocusRect(&field.box, front);
  }
  plain_font();
  DrawControls(window);
  if (field.text) {
    on_white();
    EraseRect(&field.box);
    TEUpdate(&field.box, field.text);
  }
  on_gray();
}

static ControlHandle add(int id, short left, short top, short right, short bottom, ConstStr255Param name, short proc, int value) {
  ControlHandle c;
  Rect r;
  SetRect(&r, left, top, right, bottom);
  c = NewControl(window, &r, name, false, (short)value, 0, 1, proc, 0);
  if (c && control_count < CONTROLS) {
    controls[control_count].handle = c;
    controls[control_count++].id = id;
  }
  return c;
}

static ControlHandle control(int id) {
  int i;
  for (i = 0; i < control_count; i++)
    if (controls[i].id == id)
      return controls[i].handle;
  return NULL;
}

static void enable(ControlHandle c, int on) {
  if (on)
    ActivateControl(c);
  else
    DeactivateControl(c);
}

static void open_field(short left, short top, short right, short bottom, char *to, size_t size) {
  Rect r;
  field.to = to;
  field.size = size;
  SetRect(&field.box, left, top, right, bottom);
  r = field.box;
  InsetRect(&r, 3, page == USER ? 2 : 3);
  on_white();
  field.text = TENew(&r, &r);
  if (!field.text)
    return;
  TEAutoView(true, field.text);
  TESetText(to, (long)strlen(to), field.text);
  TESetSelect(0, page == USER ? 32767 : 0, field.text);
  if (front)
    TEActivate(field.text);
  on_gray();
}

/* Keeps the text of the field in the choice. */
static void keep_field(void) {
  long n;
  if (!field.text)
    return;
  n = (*field.text)->teLength;
  if (n > (long)field.size - 1)
    n = (long)field.size - 1;
  memcpy(field.to, *(*field.text)->hText, (size_t)n);
  field.to[n] = 0;
}

static void close_field(void) {
  keep_field();
  if (field.text)
    TEDispose(field.text);
  field.text = NULL;
}

static void disk_menu(ControlHandle c) {
  MenuHandle m = NewMenu(200, "\p");
  int i;
  for (i = 0; i < disk_count; i++) {
    AppendMenu(m, "\pdisk");
    SetMenuItemText(m, (short)(i + 1), disks[i].name);
  }
  InsertMenu(m, -1);
  SetControlData(c, 0, kControlPopupButtonMenuHandleTag, sizeof m, (Ptr)&m);
  SetControlMinimum(c, 1);
  SetControlMaximum(c, (short)disk_count);
  SetControlValue(c, (short)(choice.disk + 1));
}

/* The button that Return presses. */
static int default_button(void) { return page != DONE ? C_NEXT : restart ? C_RESTART : C_BACK; }

static void go(int to) {
  Boolean yes = true;
  ControlHandle c;
  GrafPtr port;
  int i;
  GetPort(&port);
  close_field();
  if (license)
    TEDispose(license);
  license = NULL;
  while (control_count)
    DisposeControl(controls[--control_count].handle);
  bar = NULL;
  DeleteMenu(200);
  page = to;
  on_gray();
  plain_font();
  switch (page) {
  case LICENSE:
    open_license();
    controls[control_count].handle = license_bar;
    controls[control_count++].id = 0;
    break;
  case PLACE:
    find_copies();
    c = NewControl(window, &(Rect){TOP + 38, LEFT + 134, TOP + 58, RIGHT - 14}, "\p", false, 0, -12345, 0, kControlPopupButtonProc, 0);
    controls[control_count].handle = c;
    controls[control_count++].id = C_DISK;
    disk_menu(c);
    enable(c, !choice.update);
    enable(add(C_FOLDER, LEFT, TOP + 226, LEFT + 130, TOP + 246, "\pChoose Folder\311", kControlPushButtonProc, 0), !choice.update);
    break;
  case USERS:
  case PARTS:
    list_top = list_at = 0;
    list_bar = NewControl(window, &(Rect){LIST, RIGHT - 16, (short)(LIST + ROWS * ROW), RIGHT}, "\p", false, 0, 0, (short)(LAST + 1 > ROWS ? LAST + 1 - ROWS : 0),
                          kControlScrollBarLiveProc, 0);
    SetControlViewSize(list_bar, ROWS);
    controls[control_count].handle = list_bar;
    controls[control_count++].id = 0;
    if (page == USERS) {
      add(C_PASSWORDS, LEFT, TOP + 172, RIGHT, TOP + 190, "\pOther users may log in with their Mac password too", kControlCheckBoxProc, choice.passwords);
      break;
    }
    add(C_ALL, LEFT, TOP + 212, LEFT + 88, TOP + 232, "\pSelect All", kControlPushButtonProc, 0);
    add(C_NO, LEFT + 98, TOP + 212, LEFT + 186, TOP + 232, "\pBasic Only", kControlPushButtonProc, 0);
    break;
  case USER:
    open_field(LEFT + 100, TOP + 42, LEFT + 340, TOP + 62, choice.user, sizeof choice.user);
    break;
  case SERVER:
    add(C_SERVER, LEFT, TOP, RIGHT, TOP + 18, "\pTurn on the SSH server", kControlCheckBoxProc, choice.server);
    open_field(LEFT, TOP + 104, RIGHT, TOP + 146, choice.allow, sizeof choice.allow);
    enable(add(C_FILE, LEFT, TOP + 156, LEFT + 110, TOP + 176, "\pFrom File\311", kControlPushButtonProc, 0), 1);
    break;
  case KEYS: {
    static const unsigned char *const names[] = {"\pKeep the key pair that is on this Mac", "\pMake a new key pair", "\pInstall a key pair from another computer", "\pNot now"};
    int row = 0;
    for (i = 0; i < 4; i++)
      if (i == KEYS_KEEP ? have_pair : i == KEYS_NONE ? !have_pair : 1) {
        add(C_KEYS + i, LEFT, (short)(TOP + 44 + row * 22), RIGHT, (short)(TOP + 62 + row * 22), names[i], kControlRadioButtonProc, choice.keys == i);
        row++;
      }
    if (choice.keys == KEYS_PASTE) {
      open_field(LEFT, TOP + 122, RIGHT, TOP + 228, choice.pair, sizeof choice.pair);
      add(C_FILE, RIGHT - 110, TOP + 236, RIGHT, TOP + 256, "\pFrom File\311", kControlPushButtonProc, 0);
    }
    break;
  }
  case COPY:
    bar = NewControl(window, &(Rect){TOP + 56, LEFT + 14, TOP + 70, RIGHT - 14}, "\p", false, 0, 0, 1000, kControlProgressBarProc, 0);
    controls[control_count].handle = bar;
    controls[control_count++].id = 0;
    break;
  case DONE:
    if (public_line[0])
      add(C_COPY, LEFT, HEIGHT - 33, LEFT + 130, HEIGHT - 13, "\pCopy Public Key", kControlPushButtonProc, 0);
    break;
  }
  if (page != COPY)
    enable(add(C_BACK, RIGHT - 200, HEIGHT - 33, RIGHT - 110, HEIGHT - 13, page == DONE ? "\pQuit" : "\pGo Back", kControlPushButtonProc, 0), page != WELCOME);
  add(page == DONE ? C_RESTART : C_NEXT, RIGHT - 92, HEIGHT - 33, RIGHT, HEIGHT - 13,
             page == READY ? "\pInstall" : page == COPY ? "\pStop" : page == DONE ? "\pRestart" : "\pContinue",
             kControlPushButtonProc, 0);
  if (page != COPY)
    SetControlData(control(default_button()), 0, kControlPushButtonDefaultTag, sizeof yes, (Ptr)&yes);
  for (i = 0; i < control_count; i++)
    SetControlVisibility(controls[i].handle, true, false);
  draw_page();
  ValidRect(&window->portRect);
  SetPort(port);
}

/* ---- files ---- */

static void event(EventRecord *ev);

static pascal void behind(NavEventCallbackMessage what, NavCBRecPtr cb, void *data) {
  (void)data;
  if (what == kNavCBEvent && cb->eventData.eventDataParms.event->what == updateEvt)
    event(cb->eventData.eventDataParms.event);
}

/* Lets the user choose a file or a folder. noErr, userCanceledErr or an error. */
static OSErr choose(int folder, FSSpec *file) {
  NavDialogOptions how;
  NavReplyRecord reply;
  NavEventUPP events = NewNavEventUPP(behind);
  AEKeyword word;
  DescType type;
  Size got;
  OSErr err = NavGetDefaultDialogOptions(&how);
  if (folder) {
    static const unsigned char about[] = "\pThe folder Unix is made in the folder that you choose.";
    memcpy(how.windowTitle, "\pChoose a Folder", 16);
    memcpy(how.message, about, sizeof about - 1);
  } else {
    memcpy(how.windowTitle, "\pChoose a Key", 13);
    memcpy(how.actionButtonLabel, "\pOpen", 5);
    how.dialogOptionFlags = 7;  /* kNavNoTypePopup, kNavDontAutoTranslate, kNavDontAddTranslateItems */
  }
  memset(&reply, 0, sizeof reply);
  if (err == noErr)
    err = folder ? NavChooseFolder(NULL, &reply, &how, events, NULL, NULL) : NavGetFile(NULL, &reply, &how, events, NULL, NULL, NULL, NULL);
  DisposeNavEventUPP(events);
  if (err == noErr && !reply.validRecord)
    err = userCanceledErr;
  if (err == noErr)
    err = AEGetNthPtr(&reply.selection, 1, typeFSS, &word, &type, file, sizeof *file, &got);
  if (reply.validRecord)
    NavDisposeReply(&reply);
  InitCursor();
  return err;
}

static void choose_folder(void) {
  CInfoPBRec pb;
  FSSpec at;
  int i;
  OSErr err = choose(1, &at);
  if (err == userCanceledErr)
    return;
  memset(&pb, 0, sizeof pb);
  pb.dirInfo.ioNamePtr = at.name;
  pb.dirInfo.ioVRefNum = at.vRefNum;
  pb.dirInfo.ioDrDirID = at.parID;
  if (err == noErr)
    err = PBGetCatInfoSync(&pb);
  for (i = 0; i < disk_count && disks[i].vref != at.vRefNum; i++)
    ;
  if (err != noErr || i == disk_count) {
    alert(kAlertStopAlert, "\pMacBash can't be installed there.", "Choose a folder on a hard disk that is not locked.", NULL);
    return;
  }
  choice.disk = i;
  choice.dir = pb.dirInfo.ioDrDirID;
  set_path();
  go(PLACE);
}

static void key_from_file(void) {
  static char text[8192];
  FSSpec file;
  long n = (long)field.size - 1, i, k;
  short f;
  OSErr err = choose(0, &file);
  if (err == userCanceledErr)
    return;
  if (err == noErr && (err = FSpOpenDF(&file, fsRdPerm, &f)) == noErr) {
    err = FSRead(f, &n, text);
    FSClose(f);
    if (err == eofErr)
      err = noErr;
  }
  if (err != noErr) {
    alert(kAlertStopAlert, "\pThe file can't be opened.", "", NULL);
    return;
  }
  for (i = k = 0; i < n; i++)
    if (text[i] && !(text[i] == '\n' && i && text[i - 1] == '\r'))
      text[k++] = text[i] == '\n' ? '\r' : text[i];
  on_white();
  TESetText(text, k, field.text);
  TESetSelect(0, 0, field.text);
  keep_field();
  memset(text, 0, sizeof text);
  draw_page();
}

/* ---- installing ---- */

static int stopped;

static void failed(ConstStr255Param title, const char *why) { alert(kAlertStopAlert, title, why, NULL); }

static void add_result(const char *text) {
  size_t n = strlen(result);
  snprintf(result + n, sizeof result - n, "%s%s", n ? "\n" : "", text);
}

/* The copying: a program does it, and tells how far it is. */
static int copy_files(char *why, size_t size) {
  static char line[1024];
  char *args[8 + 2 * PARTS_MOST], *said;
  int n = 0, i, from, status = 0, err;
  size_t have = 0;
  pid_t pid;
  args[n++] = "sshd", args[n++] = "setup", args[n++] = "--to", args[n++] = choice.path, args[n++] = "--user", args[n++] = choice.user;
  for (i = 0; i < part_count; i++)
    if (parts[i].on)
      args[n++] = "--package", args[n++] = parts[i].name;
  args[n++] = FILES;
  args[n] = NULL;
  why[0] = 0;
  err = start(NEW_SSHD, args, NULL, &pid, &from);
  if (err) {
    snprintf(why, size, "The program that copies does not start: %s", strerror(err));
    return 0;
  }
  fcntl(from, F_SETFL, fcntl(from, F_GETFL) | O_NONBLOCK);
  for (;;) {
    EventRecord ev;
    ssize_t got = read(from, line + have, sizeof line - 1 - have);
    if (got == 0)
      break;
    if (got > 0) {
      have += (size_t)got;
      line[have] = 0;
      while ((said = strchr(line, '\n')) != NULL) {
        long done, total;
        *said++ = 0;
        if (sscanf(line, "@ %ld %ld", &done, &total) == 2) {
          on_gray();
          SetControlValue(bar, (short)(total ? (double)done / (double)total * 1000 : 0));
        } else if (line[0] == '*') {
          add_result(line + 2);
        } else if (line[0] == '=') {
          restart |= !strcmp(line, "= restart");
        } else {
          snprintf(now, sizeof now, "%s", line);
          snprintf(why, size, "%s", !strncmp(line, "sshd: ", 6) ? line + 6 : line);
          draw_now();
        }
        have -= (size_t)(said - line);
        memmove(line, said, have + 1);
      }
      if (have == sizeof line - 1)
        have = 0;
    }
    if (WaitNextEvent(everyEvent, &ev, got > 0 ? 0 : 6, NULL))
      event(&ev);
    if (stopped == 1) {
      kill(pid, SIGTERM);
      stopped = 2;
    }
  }
  close(from);
  waitpid(pid, &status, 0);
  if (stopped)
    snprintf(why, size, "It is not complete. Open Install MacBash again to finish it.");
  return !status && !stopped;
}

static void step(const char *what) {
  snprintf(now, sizeof now, "%s", what);
  draw_now();
}

static void install(void) {
  char why[600], name[80], path[1200];
  char *off[] = {"sshd", "off", NULL}, *on[] = {"sshd", "on", NULL};
  char *make[] = {"ssh-keygen", "-C", name, NULL}, *paste[] = {"ssh-keygen", "--install", "--replace", "-", NULL};
  char *allow[] = {"ssh-keygen", "--allow", "-", NULL}, *make_for[] = {"ssh-keygen", "--for", path, NULL};
  char *passwords[] = {"sshd", "passwords", choice.passwords ? "on" : "off", NULL};
  char *server[] = {"sshd", "install", prepared ? FILES "/ssh" : "/usr/lib/macbash", NULL};
  struct passwd *user;
  int good;
  copying = 1, stopped = 0, restart = 0;
  result[0] = public_line[0] = 0;
  go(COPY);
  /* A server that runs would keep its old program until the Mac starts again. */
  if (server_was == 1) {
    int fd = open(SERVER_WAS_ON, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    step("Turning the SSH server off meanwhile");
    if (fd >= 0)
      fsync(fd), close(fd);                     /* on the disk before anything else, for a power failure */
    run(NEW_SSHD, off, NULL, why, sizeof why);
  }
  step(choice.update ? "Preparing the update" : "Preparing the installation");
  if (!copy_files(why, sizeof why)) {
    if (server_was == 1 && run(NEW_SSHD, on, NULL, path, sizeof path))
      unlink(SERVER_WAS_ON);
    copying = 0;
    failed(stopped ? "\pThe installation was stopped." : "\pMacBash is not installed.", why);
    go(READY);
    return;
  }
  mac_unix_root_again();
  SetControlValue(bar, 1000);

  user = getpwuid(getuid());
  snprintf(name, sizeof name, "%s@mac", choice.user);
  if (has("ssh") && (choice.keys == KEYS_MAKE || choice.keys == KEYS_PASTE)) {
    step(choice.keys == KEYS_MAKE ? "Making your key pair" : "Installing your key pair");
    snprintf(path, sizeof path, "%s/.ssh", user->pw_dir);
    mkdir(path, 0700);
    if (choice.keys == KEYS_MAKE && have_pair) {
      static const char *const files[] = {"", ".pub"};
      char old[1200];
      int i;
      for (i = 0; i < 2; i++) {
        snprintf(path, sizeof path, "%s/.ssh/id_ed25519%s", user->pw_dir, files[i]);
        snprintf(old, sizeof old, "%s/.ssh/id_ed25519%s.old", user->pw_dir, files[i]);
        unlink(old);
        rename(path, old);
      }
    }
    good = choice.keys == KEYS_MAKE ? run(KEYGEN, make, NULL, why, sizeof why) : run(KEYGEN, paste, choice.pair, why, sizeof why);
    if (good)
      have_pair = 1, choice.keys = KEYS_KEEP;
    else
      failed("\pThere is no key pair.", why), add_result("SSH keys: there are none. Terminal's menu SSH can make them.");
    memset(choice.pair, 0, sizeof choice.pair);
  }
  snprintf(path, sizeof path, "%s/.ssh/id_ed25519.pub", user->pw_dir);
  if (have_pair && read_file(path, public_line, sizeof public_line) > 0)
    public_line[strcspn(public_line, "\r\n")] = 0;
  if (has("sshd") && choice.allow[0] && !run(KEYGEN, allow, choice.allow, why, sizeof why))
    failed("\pThe public key is not accepted.", why);
  if (has("sshd") && user_count) {
    char names[300] = "";
    int i;
    for (i = 0; i < user_count; i++) {
      size_t n = strlen(names);
      if (!users[i].on)
        continue;
      snprintf(path, sizeof path, "Making a key pair for %s", users[i].name);
      step(path);
      snprintf(path, sizeof path, "/home/%s", users[i].name);
      if (run(KEYGEN, make_for, NULL, why, sizeof why))
        snprintf(names + n, sizeof names - n, "%s%s", n ? ", " : "Key pairs for other users, in .ssh in their home folders: ", users[i].name);
      else
        failed("\pA user has no key pair.", why);
    }
    if (names[0])
      add_result(names);
  }
  /* A server that is off is brought up to date too, and stays off. */
  if (!has("sshd") && server_was == 1) {        /* it was turned off for the update, and stays the one that it was */
    run(NEW_SSHD, on, NULL, why, sizeof why);
  } else if (has("sshd") && (choice.server || server_was >= 0)) {
    step("Setting up the SSH server");
    good = run(SSHD, server, NULL, why, sizeof why) && (!user_count || run(SSHD, passwords, NULL, why, sizeof why)) && run(SSHD, choice.server ? on : off, NULL, why, sizeof why);
    if (!good)
      failed("\pThe SSH server is not set up.", why);
    if (choice.server || !good)
      add_result(why);
    server_was = choice.server;
  }
  unlink(SERVER_WAS_ON);
  tell_about_terminal();
  copying = 0;
  go(DONE);
}

/* ---- the buttons ---- */

/* The page after or before this one: without ssh there is no key, and without its server nobody who logs in. */
static int next_page(int by) {
  int to = page + by;
  while ((!has("ssh") && to == KEYS) || (!has("sshd") && (to == SERVER || to == USERS)) || (!user_count && to == USERS) || (to == LICENSE && !license_text()))
    to += by;
  return to;
}

static void restart_mac(void) {
  AEAddressDesc finder;
  AppleEvent ae, reply;
  OSType who = 'MACS';
  if (AECreateDesc(typeApplSignature, &who, sizeof who, &finder) != noErr)
    return;
  if (AECreateAppleEvent('FNDR', 'rest', &finder, kAutoGenerateReturnID, kAnyTransactionID, &ae) == noErr) {
    AESend(&ae, &reply, kAENoReply, kAENormalPriority, kAEDefaultTimeout, NULL, NULL);
    AEDisposeDesc(&ae);
  }
  AEDisposeDesc(&finder);
}

/* The Unix folder that programs use from now on is the one at path, also for the C library here and in the programs that this one starts. */
static void take_copy(const struct copy *c) {
  char path[1200];
  int i;
  strcpy(path, c->path);
  for (i = 0; i < copy_count; i++)
    if (!strcmp(copies[i].path, path))
      memmove(&copies[i], &copies[i + 1], (size_t)(--copy_count - i) * sizeof *copies);
  setenv("UNIX_ROOT", path, 1);
  mac_unix_root_again();
  look_around();
}

/* The place of the installation: a second MacBash, an older version, and a folder Unix that is something else each get a question. */
static int place_is_good(void) {
  static int told, older;
  char why[600], path[1300], at[600];
  if (!choice.update && copy_count && !told) {
    told = 1;
    snprintf(at, sizeof at, "%.150s", mac_path(copies[0].path));
    snprintf(why, sizeof why, "%s%s is in %s. Update it, and keep your home folder and settings. Or install another one, which programs use from then on.",
             copies[0].version[0] ? "Version " : "It", copies[0].version, at);
    if (ask(kAlertCautionAlert, "\pMacBash is on this Mac already.", why, "\pUpdate It", "\pInstall Another", kAlertStdAlertOKButton, 0)) {
      take_copy(&copies[0]);
      go(PLACE);
      return 0;
    }
  } else if (choice.update && copy_count && !told) {
    told = 1;
    snprintf(at, sizeof at, "%.150s", mac_path(copies[0].path));
    snprintf(why, sizeof why, "%s The other is in %s. Programs don't use it, and it is not changed. If you don't need its home folder, you can throw it away.",
             "The one that you use is updated.", at);
    if (!alert(kAlertCautionAlert, "\pThere is a second MacBash on this Mac.", why, "\pContinue"))
      return told = 0;
  }
  if (choice.update && installed[0] && compare(version, installed) < 0 && !older) {
    snprintf(why, sizeof why, "MacBash %s is on this Mac, and this disk has %s. Your files stay, but the older programs may not understand newer settings.", installed, version);
    if (!ask(kAlertCautionAlert, "\pThis disk has an older version.", why, "\pInstall Older", (ConstStr255Param)kAlertDefaultCancelText, kAlertStdAlertCancelButton, kAlertStdAlertCancelButton))
      return 0;
    older = 1;
  }
  if (!choice.update) {
    int stopped_there;
    if (access(choice.path, F_OK) == 0 && !read_version(choice.path, path, sizeof path, &stopped_there)) {
      if (!alert(kAlertCautionAlert, "\pThere is a folder Unix already, which is not MacBash's.",
                 "MacBash can be installed into it. Files that are in the way go to its folder var:backup, and nothing is thrown away. Or click Cancel and choose another place.", "\pInstall into It"))
        return 0;
    }
  }
  return 1;
}

/* Is what this page has all right? An alert says what is not. */
static int page_is_good(void) {
  char why[600];
  keep_field();
  if (page == PLACE && !place_is_good())
    return 0;
  if ((page == PARTS || page == READY) && needed() > (double)disks[choice.disk].space) {
    if (choice.update)
      return alert(kAlertCautionAlert, "\pThere may not be enough space on the disk.", "The new files take the place of the old ones, so the update may fit all the same.", "\pContinue");
    failed("\pThere is not enough space on the disk.", "Choose another disk, or install less.");
    return 0;
  }
  if (page == USER && !good_name(choice.user)) {
    failed("\pThis can't be a user name.", "It begins with a small letter, and has only small letters, digits, - and _.");
    return 0;
  }
  if (page == USER && strcmp(choice.user, choice.was) && choice.update) {
    snprintf(why, sizeof why, "%s/home/%s", choice.path, choice.user);
    if (access(why, F_OK) == 0) {
      failed("\pThere is a home folder with this name already.", "Choose another name, or move that folder first.");
      return 0;
    }
  }
  if (page == SERVER && choice.allow[0] && strncmp(choice.allow, "ssh-ed25519 ", 12)) {
    failed("\pThis is not a public key that works here.", "It is a line that begins with ssh-ed25519. The command ssh-keygen -t ed25519 makes a pair on the other computer.");
    return 0;
  }
  if (page == KEYS && choice.keys == KEYS_PASTE) {
    char *check[] = {"ssh-keygen", "--check", "-", NULL};
    if (!choice.pair[0]) {
      failed("\pThe private key is missing.", "It is the text from BEGIN OPENSSH PRIVATE KEY to END OPENSSH PRIVATE KEY.");
      return 0;
    }
    if (!run(NEW_KEYGEN, check, choice.pair, why, sizeof why)) {
      failed("\pThis key does not work here.", why);
      return 0;
    }
  }
  return 1;
}

static void copy_text(const char *text) {
  ZeroScrap();
  PutScrap((long)strlen(text), 'TEXT', (Ptr)text);
}

static void press(int id) {
  int i;
  if (id == C_NEXT && page == COPY) {
    if (alert(kAlertCautionAlert, "\pStop the installation?", "MacBash is not complete then.", "\pStop"))
      stopped = 1;
  } else if (id == C_RESTART) {
    restart_mac();
    quitting = 1;
  } else if (id == C_NEXT && page_is_good()) {
    if (page == READY)
      install();
    else
      go(next_page(1));
  } else if (id == C_BACK) {
    if (page == DONE)
      quitting = 1;
    else if (page > WELCOME)
      go(next_page(-1));
  } else if (id == C_DISK) {
    i = GetControlValue(control(C_DISK)) - 1;
    if (i != choice.disk && i >= 0 && i < disk_count) {
      choice.disk = i;
      choice.dir = ROOT_FOLDER;
      set_path();
    }
    draw_page();
  } else if (id == C_FOLDER) {
    choose_folder();
  } else if (id == C_FILE) {
    key_from_file();
  } else if (id == C_COPY) {
    copy_text(public_line);
  } else if (id == C_ALL || id == C_NO) {
    for (i = 0; i < part_count; i++)
      parts[i].on = id == C_ALL && (!parts[i].extra || parts[i].on);
    draw_list();
    draw_space();
  } else if (id == C_SERVER) {
    choice.server = !choice.server;
    SetControlValue(control(C_SERVER), (short)choice.server);
  } else if (id == C_PASSWORDS) {
    choice.passwords = !choice.passwords;
    SetControlValue(control(C_PASSWORDS), (short)choice.passwords);
  } else if (id >= C_KEYS && id < C_KEYS + 4 && choice.keys != id - C_KEYS) {
    choice.keys = id - C_KEYS;
    go(KEYS);
  }
}

static void ask_question(void) {
  Point p;
  int in = 1, was = 0;
  NormalizeThemeDrawingState();
  do {
    GetMouse(&p);
    in = PtInRect(p, &question);
    if (in != was)
      draw_question(was = in);
  } while (StillDown());
  draw_question(0);
  if (in)
    alert(kAlertNoteAlert, "\pAbout this page", help[page], NULL);
  on_gray();
}

/* ---- events ---- */

static void edit(short item) {
  if (!field.text)
    return;
  on_white();
  if ((item == E_CUT || item == E_COPY) && (*field.text)->selStart != (*field.text)->selEnd) {
    ZeroScrap();
    if (item == E_CUT)
      TECut(field.text);
    else
      TECopy(field.text);
    TEToScrap();
  } else if (item == E_PASTE && TEFromScrap() == noErr) {
    long i, n;
    char *c;
    TEPaste(field.text);
    n = (*field.text)->teLength;
    c = *(*field.text)->hText;
    for (i = 0; i < n; i++)
      if (c[i] == '\n')
        c[i] = '\r';            /* pasted text may have the line ends of Unix */
    TECalText(field.text);
    EraseRect(&field.box);
    TEUpdate(&field.box, field.text);
  } else if (item == E_ALL) {
    TESetSelect(0, 32767, field.text);
  }
  on_gray();
  if (page == USER)
    keep_field(), draw_user(), on_gray();
}

static void quit(void) {
  if (copying)
    press(C_NEXT);
  else
    quitting = 1;
}

static void menu(long choice_made) {
  short item = (short)choice_made;
  switch (choice_made >> 16) {
  case M_APPLE:
    if (item == 1)
      alert(kAlertPlainAlert, "\pInstall MacBash", "MacBash is a Unix shell with its tools, compilers and an SSH server for Mac OS 9.", NULL);
    break;
  case M_FILE:
    quit();
    break;
  case M_EDIT:
    edit(item);
    break;
  }
  HiliteMenu(0);
}

static void type(char c) {
  if (((page == PARTS || page == USERS) && list_key(c)) || (page == LICENSE && license_key(c)))
    return;
  if (c == '\r' || c == 3) {
    int id = default_button();
    ControlHandle next = control(id);
    long ticks;
    if (page == COPY)
      return;
    HiliteControl(next, kControlButtonPart);
    Delay(8, &ticks);
    HiliteControl(next, 0);
    press(id);
    return;
  }
  if (page == COPY && c == 27) {
    press(C_NEXT);
    return;
  }
  if (!field.text)
    return;
  if (page == USER && (unsigned char)c > ' ' && c != 127) {
    c = (char)tolower((unsigned char)c);
    if ((!islower((unsigned char)c) && !isdigit((unsigned char)c) && c != '-' && c != '_') ||
        ((*field.text)->teLength >= 31 && (*field.text)->selStart == (*field.text)->selEnd)) {
      SysBeep(1);
      return;
    }
  }
  if (page == USER && (c == ' ' || c == '\t'))
    return;
  on_white();
  ObscureCursor();
  TEKey(c, field.text);
  on_gray();
  if (page == USER) {
    keep_field();
    draw_user();
    on_gray();
    DrawThemeEditTextFrame(&field.box, kThemeStateActive);
    DrawThemeFocusRect(&field.box, true);
    on_white();
    TEUpdate(&field.box, field.text);
    on_gray();
  }
}

static void click(EventRecord *ev) {
  ControlHandle c;
  Point at = ev->where;
  short part;
  int i;
  SetPort(window);
  GlobalToLocal(&at);
  if (PtInRect(at, &question) && help[page][0]) {
    ask_question();
    return;
  }
  if (field.text && PtInRect(at, &field.box)) {
    on_white();
    TEClick(at, (ev->modifiers & shiftKey) != 0, field.text);
    on_gray();
    return;
  }
  if ((page == PARTS || page == USERS) && at.h >= LEFT && at.h < RIGHT - 16 && at.v >= LIST && at.v < LIST + ROWS * ROW) {
    select_row(list_top + (at.v - LIST) / ROW, 1);
    return;
  }
  on_gray();
  plain_font();
  part = FindControl(at, window, &c);
  if (!part || !c)
    return;
  if ((page == PARTS || page == USERS) && c == list_bar) {
    static ControlActionUPP action;
    if (!action)
      action = NewControlActionUPP(scroll_action);
    TrackControl(c, at, action);
    on_gray();
    return;
  }
  if (page == LICENSE && c == license_bar) {
    static ControlActionUPP action;
    if (!action)
      action = NewControlActionUPP(license_action);
    TrackControl(c, at, action);
    on_gray();
    return;
  }
  for (i = 0; i < control_count && controls[i].handle != c; i++)
    ;
  if (i < control_count && TrackControl(c, at, (ControlActionUPP)-1))
    press(controls[i].id);
}

static void event(EventRecord *ev) {
  WindowPtr w;
  short part;
  switch (ev->what) {
  case updateEvt:
    if ((WindowPtr)ev->message == window) {
      BeginUpdate(window);
      draw_page();
      EndUpdate(window);
    }
    break;
  case activateEvt:
    if ((WindowPtr)ev->message != window)
      break;
    front = ev->modifiers & activeFlag;
    if (field.text) {
      on_white();
      if (front)
        TEActivate(field.text);
      else
        TEDeactivate(field.text);
      on_gray();
    }
    break;
  case mouseDown:
    part = FindWindow(ev->where, &w);
    if (part == inMenuBar)
      menu(MenuSelect(ev->where));
    else if (part == inSysWindow)
      SystemClick(ev, w);
    else if (w != window)
      break;
    else if (part == inDrag)
      DragWindow(w, ev->where, &screen.screenBits.bounds);
    else if (part == inGoAway && TrackGoAway(w, ev->where))
      quit();
    else if (part == inContent && FrontWindow() != window)
      SelectWindow(window);
    else if (part == inContent)
      click(ev);
    break;
  case keyDown:
  case autoKey:
    if (ev->modifiers & cmdKey) {
      if ((char)ev->message == '.' && page == COPY)
        press(C_NEXT);
      else
        menu(MenuKey((char)ev->message));
    } else {
      type((char)ev->message);
    }
    break;
  case kHighLevelEvent:
    AEProcessAppleEvent(ev);
    break;
  }
}

static pascal OSErr quit_event(const AppleEvent *ae, AppleEvent *reply, long data) {
  (void)ae, (void)reply, (void)data;
  if (copying)
    return userCanceledErr;
  quitting = 1;
  return noErr;
}

static void make_menus(void) {
  MenuHandle m = NewMenu(M_APPLE, "\p\024");
  AppendMenu(m, "\pAbout Install MacBash\311;(-");
  AppendResMenu(m, 'DRVR');
  InsertMenu(m, 0);
  m = NewMenu(M_FILE, "\pFile");
  AppendMenu(m, "\pQuit/Q");
  InsertMenu(m, 0);
  m = NewMenu(M_EDIT, "\pEdit");
  AppendMenu(m, "\p(Undo/Z;(-;Cut/X;Copy/C;Paste/V;(-;Select All/A");
  InsertMenu(m, 0);
  DrawMenuBar();
}

int main(void) {
  SInt32 version = 0;
  EventRecord ev;
  Rect r;
  ControlRef root;
  struct stat st;
  InitGraf(&screen.thePort);
  InitFonts();
  InitWindows();
  InitMenus();
  TEInit();
  InitDialogs(NULL);
  InitCursor();
  RegisterAppearanceClient();
  make_menus();
  AEInstallEventHandler(kCoreEventClass, kAEQuitApplication, NewAEEventHandlerUPP(quit_event), 0, false);
  Gestalt(gestaltSystemVersion, &version);
  if (version < 0x0860) {
    failed("\pMacBash needs Mac OS 8.6 or newer.", "This Mac has an older system.");
    return 1;
  }
  if (stat(NEW_SSHD, &st) < 0) {
    failed("\pThe folder MacBash Files is missing.", "Open Install MacBash on its disk, where that folder is beside it.");
    return 1;
  }
  if (other_user()) {
    failed("\pOnly the owner of this Mac can install MacBash.",
           "Multiple Users is on, and another user is logged in. Log out, log in as the owner, and open Install MacBash again. All users can use MacBash then.");
    return 1;
  }
  look_around();
  if (!disk_count) {
    failed("\pThere is no disk to install MacBash on.", "It needs a hard disk that is not locked.");
    return 1;
  }
  depth = (*(*GetMainDevice())->gdPMap)->pixelSize;
  SetRect(&r, (short)((screen.screenBits.bounds.right - WIDTH) / 2), (short)((screen.screenBits.bounds.bottom - HEIGHT) / 2 + 10), 0, 0);
  r.right = (short)(r.left + WIDTH);
  r.bottom = (short)(r.top + HEIGHT);
  window = NewCWindow(NULL, &r, "\pInstall MacBash", false, noGrowDocProc, (WindowPtr)-1, true, 0);
  SetPort(window);
  CreateRootControl(window, &root);
  SetThemeWindowBackground(window, kThemeBrushDialogBackgroundActive, false);
  ShowWindow(window);
  go(WELCOME);
  while (!quitting) {
    if (field.text) {
      on_white();
      TEIdle(field.text);
      on_gray();
    }
    if (WaitNextEvent(everyEvent, &ev, 15, NULL))
      event(&ev);
  }
  return 0;
}
