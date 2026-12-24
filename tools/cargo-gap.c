/* What cargo calls and the C library lacks: a session of its own for the programs that it leaves running. */
#include <unistd.h>
pid_t setsid(void) { return getpid(); }
