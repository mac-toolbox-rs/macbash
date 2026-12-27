/* "Install" on the disk that tools/cargo-install-disk.py makes: runs the script install.sh beside it with the disk's
   own bash, in the user's home folder. The Unix folder must be there (tools/install-disk.py). */
#include <macspawn.h>
#include <pwd.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

extern char **environ;

static int install(void) {
  char here[512], shell[600], script[600];
  char *args[] = {shell, "--noprofile", "--norc", "--no-config", script, here, NULL};
  struct passwd *user = getpwuid(getuid());
  pid_t child;
  int err, status;
  if (!mac_unix_root())
    return puts("This Mac has no Unix folder yet. Open Install MacBash first, on its own disk."), 1;
  if (!getcwd(here, sizeof here) || !user || chdir(user->pw_dir) != 0)
    return puts("Can't find your home folder. Open Terminal once, and then this again."), 1;
  snprintf(shell, sizeof shell, "%s/shell", here);
  snprintf(script, sizeof script, "%s/install.sh", here);
  setenv("HOME", user->pw_dir, 1);
  setenv("TMPDIR", "/tmp", 1);  /* the shell's $(...) keeps its text there */
  err = posix_spawn(&child, shell, NULL, NULL, args, environ);
  if (err)
    return printf("Can't start %s: %s\n", shell, strerror(err)), 1;
  if (waitpid(child, &status, 0) != child)
    return 1;
  return status != 0;
}

int main(void) {
  int failed;
  puts("Installing cargo, rustc and pef-ld. This takes some minutes.\n");
  failed = install();
  puts(failed ? "\nThey are not installed." : "\nDone. In a new Terminal window, or over SSH: cargo new app");
  return failed;
}
