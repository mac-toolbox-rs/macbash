#include "greet.h"
#include <math.h>
#include <stdlib.h>
#include <stdio.h>

int main(int argc, char **argv) {
  greet(argc > 1 ? argv[1] : "world");
  printf("The square root of 2 is %.6f.\n", sqrt(2));
  return argc > 2 ? atoi(argv[2]) : 0;
}
