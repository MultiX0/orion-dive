cmake_minimum_required(VERSION 3.13)
project(runner LANGUAGES CXX)

# Define the application target. To change its name, change BINARY_NAME in the
# top-level CMakeLists.txt, not the value here, or `flutter run` will no longer
# work.
#
# Any new source files that you add to the application should be added here.
add_executable(${BINARY_NAME}
  "awake.cc"
  "main.cc"
  "my_application.cc"
  "${FLUTTER_MANAGED_DIR}/generated_plugin_registrant.cc"
)

# Apply the standard set of build settings. This can be removed for applications
# that need different build settings.
apply_standard_settings(${BINARY_NAME})

# Add preprocessor definitions for the application ID.
add_definitions(-DAPPLICATION_ID="${APPLICATION_ID}")

# Add dependency libraries. Add any application-specific dependencies here.
target_link_libraries(${BINARY_NAME} PRIVATE flutter)
target_link_libraries(${BINARY_NAME} PRIVATE PkgConfig::GTK)

target_include_directories(${BINARY_NAME} PRIVATE "${CMAKE_SOURCE_DIR}")

# What awake.cc says to a Wayland compositor. The description of the protocol
# and the program that makes code out of it come with the headers of GTK.
pkg_check_modules(WAYLAND REQUIRED IMPORTED_TARGET wayland-client)
pkg_check_modules(PROTOCOLS REQUIRED wayland-protocols)
pkg_get_variable(PROTOCOLS_DIR wayland-protocols pkgdatadir)
find_program(WAYLAND_SCANNER wayland-scanner)
set(IDLE "idle-inhibit-unstable-v1")
set(IDLE_XML "${PROTOCOLS_DIR}/unstable/idle-inhibit/${IDLE}.xml")
set(IDLE_HEADER "${CMAKE_CURRENT_BINARY_DIR}/${IDLE}-client-protocol.h")
set(IDLE_CODE "${CMAKE_CURRENT_BINARY_DIR}/${IDLE}-protocol.c")
add_custom_command(OUTPUT "${IDLE_HEADER}" "${IDLE_CODE}"
  COMMAND "${WAYLAND_SCANNER}" client-header "${IDLE_XML}" "${IDLE_HEADER}"
  COMMAND "${WAYLAND_SCANNER}" private-code "${IDLE_XML}" "${IDLE_CODE}"
  DEPENDS "${IDLE_XML}" VERBATIM
)
target_sources(${BINARY_NAME} PRIVATE "${IDLE_HEADER}" "${IDLE_CODE}")
target_include_directories(${BINARY_NAME} PRIVATE "${CMAKE_CURRENT_BINARY_DIR}")
target_link_libraries(${BINARY_NAME} PRIVATE PkgConfig::WAYLAND)
