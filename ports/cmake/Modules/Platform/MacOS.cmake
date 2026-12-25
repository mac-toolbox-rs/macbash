# Classic Mac OS, with the Unix programs of MacBash: a C library in every program, no shared
# libraries, and no suffix for a program. (macOS is Darwin.)
set(UNIX 1)

set(CMAKE_STATIC_LIBRARY_PREFIX "lib")
set(CMAKE_STATIC_LIBRARY_SUFFIX ".a")
set(CMAKE_EXECUTABLE_SUFFIX "")
set(CMAKE_DL_LIBS "")
set(CMAKE_FIND_LIBRARY_PREFIXES "lib")
set(CMAKE_FIND_LIBRARY_SUFFIXES ".a")
set_property(GLOBAL PROPERTY TARGET_SUPPORTS_SHARED_LIBS FALSE)

# Threads are in the C library (FindThreads would look for pthread_atfork, which it lacks).
set(CMAKE_HAVE_LIBC_PTHREAD 1)

list(APPEND CMAKE_SYSTEM_PREFIX_PATH / /usr /usr/local "${CMAKE_INSTALL_PREFIX}")
list(APPEND CMAKE_SYSTEM_INCLUDE_PATH /usr/include/toolbox)
list(APPEND CMAKE_SYSTEM_LIBRARY_PATH /usr/lib/macos)
set(CMAKE_C_IMPLICIT_INCLUDE_DIRECTORIES /usr/include)
set(CMAKE_CXX_IMPLICIT_INCLUDE_DIRECTORIES /usr/include)
