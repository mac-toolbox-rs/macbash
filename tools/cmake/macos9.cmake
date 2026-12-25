# For the CMake of this computer: it makes programs for Mac OS 9 with tools/mac-cc and tools/mac-c++, which link, so that
# what CMake tries to find out by linking is true.
set(CMAKE_SYSTEM_NAME MacOS)
set(CMAKE_SYSTEM_PROCESSOR powerpc)
get_filename_component(R "${CMAKE_CURRENT_LIST_DIR}/../.." ABSOLUTE)
list(APPEND CMAKE_MODULE_PATH "${CMAKE_CURRENT_LIST_DIR}/modules")
set(CMAKE_C_COMPILER "${R}/tools/mac-cc")
set(CMAKE_CXX_COMPILER "${R}/tools/mac-c++")
set(CMAKE_C_FLAGS_INIT "-D_GNU_SOURCE")
set(CMAKE_CXX_FLAGS_INIT "-D_GNU_SOURCE")
foreach(tool ar ranlib nm)
  string(TOUPPER ${tool} name)
  set(CMAKE_${name} $ENV{BINDIR}/llvm-${tool} CACHE FILEPATH "")
endforeach()
set(CMAKE_FIND_ROOT_PATH "${R}/target/cmake-root")      # usr/include and usr/lib/macos: the C library (tools/build-cmake.sh)
set(CMAKE_FIND_ROOT_PATH_MODE_PROGRAM NEVER)      # programs are this computer's
foreach(kind LIBRARY INCLUDE PACKAGE)
  set(CMAKE_FIND_ROOT_PATH_MODE_${kind} ONLY)
endforeach()
