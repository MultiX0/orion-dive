#include <flutter/dart_project.h>
#include <flutter/flutter_view_controller.h>
#include <windows.h>

#include "flutter_window.h"
#include "utils.h"

// When the program is open already, brings its window to the front and gives it
// the link that this start came with.
static bool HandOver(const std::vector<std::string>& arguments) {
  // The system lets go of it when the process ends.
  ::CreateMutexW(nullptr, FALSE, L"Local\\io.github.multix0.orion_dive");
  if (::GetLastError() != ERROR_ALREADY_EXISTS) {
    return false;
  }
  // The other one may still be on its way up, or down.
  HWND window = nullptr;
  for (int i = 0; i < 30 && !window; ++i) {
    window = ::FindWindowW(kWindowClassName, nullptr);
    if (!window) {
      ::Sleep(100);
    }
  }
  if (!window) {
    return false;
  }
  DWORD process = 0;
  ::GetWindowThreadProcessId(window, &process);
  ::AllowSetForegroundWindow(process);
  std::string link = arguments.empty() ? std::string() : arguments.front();
  COPYDATASTRUCT data{kSecondStart, static_cast<DWORD>(link.size()),
                      link.data()};
  ::SendMessageTimeoutW(window, WM_COPYDATA, 0,
                        reinterpret_cast<LPARAM>(&data), SMTO_ABORTIFHUNG, 3000,
                        nullptr);
  return true;
}

int APIENTRY wWinMain(_In_ HINSTANCE instance, _In_opt_ HINSTANCE prev,
                      _In_ wchar_t *command_line, _In_ int show_command) {
  // Attach to console when present (e.g., 'flutter run') or create a
  // new console when running with a debugger.
  if (!::AttachConsole(ATTACH_PARENT_PROCESS) && ::IsDebuggerPresent()) {
    CreateAndAttachConsole();
  }

  std::vector<std::string> command_line_arguments =
      GetCommandLineArguments();
  if (HandOver(command_line_arguments)) {
    return EXIT_SUCCESS;
  }

  // Initialize COM, so that it is available for use in the library and/or
  // plugins.
  ::CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);

  flutter::DartProject project(L"data");

  project.set_dart_entrypoint_arguments(std::move(command_line_arguments));

  FlutterWindow window(project);
  Win32Window::Point origin(10, 10);
  Win32Window::Size size(1280, 800);
  if (!window.Create(L"Orion Dive", origin, size)) {
    return EXIT_FAILURE;
  }
  window.SetQuitOnClose(true);

  ::MSG msg;
  while (::GetMessage(&msg, nullptr, 0, 0)) {
    ::TranslateMessage(&msg);
    ::DispatchMessage(&msg);
  }

  ::CoUninitialize();
  return EXIT_SUCCESS;
}
