/* In Startup Items: starts Terminal, with the shell in it. */
#include <macspawn.h>

int main(void) { return mac_open("/Work/Unix/Terminal", 0); } /* it takes its folder as "/" */
