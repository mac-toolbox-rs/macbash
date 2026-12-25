cmake_minimum_required(VERSION 3.20)
project(hello C)

include(CheckFunctionExists)
check_function_exists(strlcpy HAVE_STRLCPY)
configure_file(config.h.in config.h)

add_executable(hello main.c greet.c)
target_include_directories(hello PRIVATE "${CMAKE_CURRENT_BINARY_DIR}")
install(TARGETS hello)
