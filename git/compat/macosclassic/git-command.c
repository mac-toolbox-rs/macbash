/* git-upload-pack and the others that another computer (or git itself)
 * starts by name. Elsewhere they are links to git; the Mac has none, so this
 * small program starts "git upload-pack" and gives back its status. */
#include <errno.h>
#include <signal.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>

extern char **environ;

int main(int argc, char **argv)
{
	const char *name = strrchr(argv[0], '/');
	char **args = calloc(argc + 2, sizeof(*args));
	pid_t pid;
	int status, err;

	name = name ? name + 1 : argv[0];
	if (!args || strncmp(name, "git-", 4)) {
		fprintf(stderr, "fatal: %s: not the name of a git command\n", name);
		return 128;
	}
	args[0] = "git";
	args[1] = (char *)name + 4;
	memcpy(args + 2, argv + 1, argc * sizeof(*args));
	err = posix_spawnp(&pid, "git", NULL, NULL, args, environ);
	if (err) {
		fprintf(stderr, "fatal: cannot run git: %s\n", strerror(err));
		return 128;
	}
	while (waitpid(pid, &status, 0) < 0)
		if (errno != EINTR)
			return 128;
	return WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status);
}
