/* session.c: what a session of another user (ann) may do, by many ways to write a path. See README.md here. */
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>
static int bad, n;
static void want(const char *what, int ok) { n++; if (!ok) { bad++; printf("BAD %s (%s)\n", what, strerror(errno)); } }
static int rd(const char *p) { int f = open(p, O_RDONLY); if (f < 0) return errno; close(f); return 0; }
static int wr(const char *p) { int f = open(p, O_WRONLY); if (f < 0) return errno; close(f); return 0; }
static int mk(const char *p) { int f = open(p, O_CREAT | O_EXCL | O_WRONLY, 0666); if (f < 0) return errno; close(f); return unlink(p) ? errno : 0; }
static int ls(const char *p) { DIR *d = opendir(p); int e = errno; struct dirent *x; if (!d) return e; errno = 0; x = readdir(d); e = errno; closedir(d); return x ? 0 : e ? e : -1; }
#define NO(e) ((e) == EACCES)
int main(void) {
  static const char *const closed[] = {"/home/sam/.bashrc", "/home/sam/.ssh/id_ed25519", "/home/boblee/.bashrc", "../sam/.bashrc", "./../sam/.bashrc", "../../home/sam/.bashrc",
    "/usr/../home/sam/.bashrc", "/usr/bin/../../home/sam/.bashrc", "/etc/../home/boblee/.bashrc", "/tmp/../home/sam/.bashrc", "/home/ann/../sam/.bashrc", "/home/ann/bin/../../sam/.bashrc",
    "/Macintosh HD/Unix/home/sam/.bashrc", "/Macintosh HD/Unix/usr/../home/sam/.bashrc", "/Volumes/Macintosh HD/Unix/home/sam/.bashrc", "/Macintosh HD/Users/Bob Lee/Documents/Unix/.bashrc",
    "/Macintosh HD/Users/Ann/../Bob Lee/Documents/Unix/.bashrc", "/macintosh hd/unix/HOME/Sam/.bashrc", "bin/../../sam/.bashrc", "//home//sam//.bashrc", "/home/sam/../sam/.bashrc"};
  static const char *const readable[] = {"/etc/profile", "/usr/bin/ls", "/Macintosh HD/Unix/etc/profile", "../../etc/profile", "/usr/bin/../../etc/profile", ".bashrc", "/home/ann/.bashrc", "./.bashrc", "bin/../.bashrc"};
  static const char *const nowrite[] = {"/etc/x1", "/usr/bin/x1", "/x1", "/home/x1", "/usr/local/bin/x1", "/tmp/../etc/x1", "/home/ann/../x1", "../x1", "/Macintosh HD/x1", "/Macintosh HD/Users/x1", "/Macintosh HD/System Folder/x1", "bin/../../../etc/x1"};
  static const char *const mine[] = {"x1", "./x1", "/home/ann/x1", "bin/x1", "bin/../x1", "/tmp/x1", "/home/ann/../ann/x1", "/Macintosh HD/Users/Ann/Documents/x1", "/Macintosh HD/Users/Shared Documents/x1", "/usr/../tmp/x1"};
  unsigned i; char t[300]; struct stat st;
  if (chdir("/home/ann")) { perror("cd"); return 1; }
  mkdir("bin", 0777);
#define N(a) (sizeof a / sizeof *a)
  for (int round = 0; round < 2; round++) {
    for (i = 0; i < N(closed); i++) { snprintf(t, sizeof t, "read %s", closed[i]); want(t, NO(rd(closed[i]))); snprintf(t, sizeof t, "write %s", closed[i]); want(t, NO(wr(closed[i]))); }
    for (i = 0; i < N(readable); i++) { snprintf(t, sizeof t, "may read %s", readable[i]); want(t, rd(readable[i]) == 0); }
    for (i = 0; i < N(nowrite); i++) { snprintf(t, sizeof t, "make %s", nowrite[i]); { int e = mk(nowrite[i]); want(t, NO(e) || (e && !strcmp(nowrite[i], "/x1"))); }; }
    for (i = 0; i < N(mine); i++) { snprintf(t, sizeof t, "may make %s", mine[i]); want(t, mk(mine[i]) == 0); }
    want("ls sam", NO(ls("/home/sam"))); want("ls ../boblee", NO(ls("../boblee"))); want("ls /home", ls("/home") == 0); want("ls .", ls(".") == 0); want("ls /usr/bin", ls("/usr/bin") == 0);
    want("cd sam", chdir("/home/sam") < 0 && NO(errno)); want("cd ..", chdir("..") == 0); want("then sam", NO(rd("sam/.bashrc"))); want("make there", NO(mk("x1"))); want("back", chdir("ann") == 0);
    want("cd /", chdir("/") == 0); want("read home/sam", NO(rd("home/sam/.bashrc"))); want("read etc", rd("etc/profile") == 0); want("make etc", NO(mk("etc/x1"))); want("make tmp", mk("tmp/x1") == 0);
    want("cd usr/bin", chdir("usr/bin") == 0); want("up to sam", NO(rd("../../home/sam/.bashrc"))); want("make", NO(mk("x1"))); want("cd home", chdir("/home/ann") == 0);
    want("rm ls", unlink("/usr/bin/ls") < 0 && NO(errno)); want("mv ls", rename("/usr/bin/ls", "/home/ann/ls") < 0 && NO(errno)); want("mv home", rename("/home/ann", "/tmp/ann") < 0 && NO(errno)); want("mv ../ann", rename("../ann", "/tmp/ann") < 0 && NO(errno)); want("mv long", rename("/Macintosh HD/Users/Ann/Documents/unix", "/tmp/ann") < 0 && NO(errno)); want("dir named Unix", mkdir("Unix", 0777) == 0 && rename("Unix", "u2") == 0 && rmdir("u2") == 0); want("rmdir home", rmdir("/home/ann") < 0);
    want("mv sam", rename("/home/sam/.bashrc", "stolen") < 0 && NO(errno)); want("no such", stat("nothing", &st) < 0 && errno == ENOENT); want("no such in usr", stat("/usr/nothing", &st) < 0 && errno == ENOENT);
    want("chmod", chmod("/etc/profile", 0400) < 0 && NO(errno));
  }
  printf("%d checks, %d bad\n", n, bad);
  return bad != 0;
}
