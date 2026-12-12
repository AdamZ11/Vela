#include <flutter/dart_project.h>
#include <flutter/flutter_view_controller.h>
#include <flutter_windows.h>
#include <windows.h>

#include <algorithm>
#include <cwchar>

#include "flutter_window.h"
#include "utils.h"

int APIENTRY wWinMain(_In_ HINSTANCE instance, _In_opt_ HINSTANCE prev,
                      _In_ wchar_t *command_line, _In_ int show_command) {
  // Attach to console when present (e.g., 'flutter run') or create a
  // new console when running with a debugger.
  if (!::AttachConsole(ATTACH_PARENT_PROCESS) && ::IsDebuggerPresent()) {
    CreateAndAttachConsole();
  }

  // Initialize COM, so that it is available for use in the library and/or
  // plugins.
  ::CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);

  flutter::DartProject project(L"data");

  std::vector<std::string> command_line_arguments =
      GetCommandLineArguments();

  project.set_dart_entrypoint_arguments(std::move(command_line_arguments));

  // Telepítő mód (--telepites, --frissites, --eltavolitas): kisebb, középre tett ablak.
  const bool setup = wcsstr(command_line, L"--telepites") != nullptr ||
                     wcsstr(command_line, L"--frissites") != nullptr ||
                     wcsstr(command_line, L"--eltavolitas") != nullptr;
  FlutterWindow window(project);
  Win32Window::Point origin(10, 10);
  Win32Window::Size size(1360, 900);
  if (setup) {
    size = Win32Window::Size(820, 540);
    RECT work;
    if (::SystemParametersInfo(SPI_GETWORKAREA, 0, &work, 0)) {
      HMONITOR monitor = ::MonitorFromPoint({work.left, work.top}, MONITOR_DEFAULTTOPRIMARY);
      const double scale = FlutterDesktopGetDpiForMonitor(monitor) / 96.0;
      const int width = static_cast<int>((work.right - work.left) / scale);
      const int height = static_cast<int>((work.bottom - work.top) / scale);
      origin = Win32Window::Point(static_cast<unsigned int>(std::max(0, (width - 820) / 2)),
                                  static_cast<unsigned int>(std::max(0, (height - 540) / 2)));
    }
  }
  if (!window.Create(setup ? L"Vela telepítő" : L"Vela", origin, size)) {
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
