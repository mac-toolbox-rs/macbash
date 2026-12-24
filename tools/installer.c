/* "Install" on the disk that tools/install-disk.py makes: copies the folder Unix beside it to the startup
   disk, and makes the SSH server start with the Mac (sshd/src/install.rs). */
#include <spawn.h>
#include <stdio.h>
#include <string.h>
#include <sys/wait.h>

extern char **environ;

int main(void) {
  char *args[] = {"ssh/sshd", "install", "--unix", "Unix", "ssh", NULL};
  pid_t child;
  int err, status = 1;
  puts("Installing Terminal, bash, git and the SSH server. This takes a minute.\n");
  err = posix_spawn(&child, args[0], NULL, NULL, args, environ);
  if (err)
    printf("Can't start %s: %s\n", args[0], strerror(err));
  else
    waitpid(child, &status, 0);
  puts(!err && status == 0 ? "\nDone. Choose Restart from the Special menu, and the server runs."
                           : "\nIt is not installed.");
  return status != 0;
}
