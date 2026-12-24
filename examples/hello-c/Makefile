# Builds "hello" with the clang of this Mac: type "make", then "./hello Ada".
CC = cc
CFLAGS = -O1 -Wall
OBJECTS = main.o greet.o

hello: $(OBJECTS)
	$(CC) -o $@ $(OBJECTS)

$(OBJECTS): greet.h

clean:
	rm -f hello $(OBJECTS)
.PHONY: clean
