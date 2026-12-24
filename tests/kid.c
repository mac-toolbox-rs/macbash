#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include <Processes.h>
#include <Events.h>
#ifdef TASK
const unsigned long __mac_main_task_stack = 256 * 1024;
#endif
int main(int argc, char **argv) {
  char buf[600];
  const char *m = argc > 1 ? argv[1] : "";
  if (!strcmp(m, "args")) {
    int i;
    printf("argc=%d", argc);
    for (i = 1; i < argc; i++) printf(" [%s]", argv[i]);
    printf(" FOO=%s cwd=%s tty=%d%d%d\n", getenv("FOO") ? getenv("FOO") : "-", getcwd(buf, sizeof buf), isatty(0), isatty(1), isatty(2));
    return 7;
  }
  if (!strcmp(m, "cat")) {
    size_t n;
    while ((n = fread(buf, 1, sizeof buf, stdin)) > 0) fwrite(buf, 1, n, stdout);
    return 0;
  }
  if (!strcmp(m, "yes")) {
    for (;;) if (puts("y") < 0) return 3;
  }
  if (!strcmp(m, "head")) {
    int n = atoi(argv[2]);
    while (n-- > 0 && fgets(buf, sizeof buf, stdin)) fputs(buf, stdout);
    return 0;
  }
  if (!strcmp(m, "seq")) {
    int i, n = atoi(argv[2]);
    for (i = 1; i <= n; i++) printf("%d\n", i);
    return 0;
  }
  if (!strcmp(m, "sum")) {
    long s = 0, k = 0;
    while (fgets(buf, sizeof buf, stdin)) s += atol(buf), k++;
    printf("%ld lines, sum %ld\n", k, s);
    return 0;
  }
  if (!strcmp(m, "both")) {
    printf("to stdout\n"); fflush(stdout);
    fprintf(stderr, "to stderr\n");
    return 0;
  }
  if (!strcmp(m, "ask")) {
    printf("name? "); fflush(stdout);
    if (!fgets(buf, sizeof buf, stdin)) { printf("(end)\n"); return 4; }
    printf("hello %s", buf);
    return 0;
  }
  if (!strcmp(m, "spin")) {   /* computes, and calls nothing */
    unsigned long t0 = TickCount(), end;
    volatile unsigned long x = 0;
    unsigned long i, n = strtoul(argv[2], NULL, 10);
    for (i = 0; i < n; i++) x += i * i;
    end = TickCount();
    printf("spin %lu %lu\n", t0, end);
    return 0;
  }
  if (!strcmp(m, "sleep")) { sleep((unsigned)atoi(argv[2])); return 0; }
  if (!strcmp(m, "vanish")) { fflush(stdout); ExitToShell(); }
  if (!strcmp(m, "abort")) abort();
  fprintf(stderr, "kid: no such mode\n");
  return 2;
}
