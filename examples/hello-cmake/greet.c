#include <stdio.h>
#include "config.h"
#include "greet.h"

void greet(const char *name) {
  printf("Hello, %s! Version %s, made by CMake for %s.\n", name, VERSION, SYSTEM);
}
