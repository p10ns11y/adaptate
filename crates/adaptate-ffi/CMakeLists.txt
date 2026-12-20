cmake_minimum_required(VERSION 3.16)
project(adaptate_ffi LANGUAGES C CXX)

set(CMAKE_C_STANDARD 11)
set(CMAKE_CXX_STANDARD 20)

find_program(CARGO_EXECUTABLE cargo REQUIRED)

set(ADAPTATE_FFI_LIB "${CMAKE_CURRENT_SOURCE_DIR}/target/release/${CMAKE_STATIC_LIBRARY_PREFIX}adaptate_ffi${CMAKE_STATIC_LIBRARY_SUFFIX}")

add_custom_command(
  OUTPUT "${ADAPTATE_FFI_LIB}"
  COMMAND "${CARGO_EXECUTABLE}" build --manifest-path "${CMAKE_CURRENT_SOURCE_DIR}/Cargo.toml" --release
  WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
  COMMENT "Building libadaptate_ffi with Cargo"
)
add_custom_target(adaptate_ffi_build DEPENDS "${ADAPTATE_FFI_LIB}")

add_library(adaptate_ffi STATIC IMPORTED GLOBAL)
add_dependencies(adaptate_ffi adaptate_ffi_build)
set_target_properties(adaptate_ffi PROPERTIES
  IMPORTED_LOCATION "${ADAPTATE_FFI_LIB}"
  INTERFACE_INCLUDE_DIRECTORIES "${CMAKE_CURRENT_SOURCE_DIR}/include"
)

enable_testing()
add_executable(adaptate_c_smoke tests/c_smoke.c)
target_link_libraries(adaptate_c_smoke PRIVATE adaptate_ffi m dl pthread)
add_test(NAME adaptate_c_smoke COMMAND adaptate_c_smoke)

add_executable(adaptate_cpp_smoke tests/cpp_smoke.cpp)
target_link_libraries(adaptate_cpp_smoke PRIVATE adaptate_ffi m dl pthread)
add_test(NAME adaptate_cpp_smoke COMMAND adaptate_cpp_smoke)
