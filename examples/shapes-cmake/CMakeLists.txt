cmake_minimum_required(VERSION 3.20)
project(shapes CXX)
set(CMAKE_CXX_STANDARD 17)

add_library(geometry STATIC circle.cpp square.cpp)
add_executable(shapes main.cpp)
target_link_libraries(shapes geometry)
