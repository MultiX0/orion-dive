# The side of the program that is written in Rust: the library the window talks to, and orion-dived, the program without a window.
# Cargo builds both, unless ORION_DIVE_NATIVE names a folder where they already lie, as a build for another processor needs it.

file(TO_CMAKE_PATH "$ENV{ORION_DIVE_NATIVE}" NATIVE)
if(NOT NATIVE)
  get_filename_component(SOURCES "${CMAKE_CURRENT_LIST_DIR}/.." ABSOLUTE)
  find_program(CARGO cargo HINTS "$ENV{HOME}/.cargo/bin" "$ENV{USERPROFILE}/.cargo/bin")
  if(NOT CARGO)
    message(FATAL_ERROR "Orion Dive needs Rust to build: https://rustup.rs")
  endif()
  set(NATIVE "${SOURCES}/target/release")
  add_custom_target(native ALL
    COMMAND "${CARGO}" build --release --target-dir "${SOURCES}/target" -p dive-ffi -p orion-dived
    WORKING_DIRECTORY "${SOURCES}" USES_TERMINAL VERBATIM)
endif()

if(WIN32)
  set(NATIVE_FILES "${NATIVE}/orion_dive.dll" "${NATIVE}/orion-dived.exe")
else()
  set(NATIVE_FILES "${NATIVE}/liborion_dive.so" "${NATIVE}/orion-dived")
endif()
install(PROGRAMS ${NATIVE_FILES} DESTINATION "${INSTALL_BUNDLE_LIB_DIR}" COMPONENT Runtime)
