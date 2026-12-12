#include <flutter/dart_project.h>
#include <flutter/flutter_view_controller.h>
#include <flutter_windows.h>
#include <windows.h>

#include <algorithm>
#include <cwchar>

#include "flutter_window.h"
#include "utils.h"

namespace {

// A telepítő tartalmának mérete logikai pontban (a design/tervek/telepito-valasztas.md szerint).
constexpr int kSetupWidth = 720;
constexpr int kSetupHeight = 460;

// Telepítő módban az ablak nem méretezhető, a tartalma pontosan 720 × 460, és a munkaterület
// közepére kerül.
void FitSetupWindow(HWND hwnd) {
  LONG_PTR style = ::GetWindowLongPtr(hwnd, GWL_STYLE);
  style &= ~static_cast<LONG_PTR>(WS_THICKFRAME | WS_MAXIMIZEBOX);
  ::SetWindowLongPtr(hwnd, GWL_STYLE, style);
  HMONITOR monitor = ::MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
  const UINT dpi = FlutterDesktopGetDpiForMonitor(monitor);
  RECT frame{0, 0, ::MulDiv(kSetupWidth, dpi, 96), ::MulDiv(kSetupHeight, dpi, 96)};
  ::AdjustWindowRectExForDpi(&frame, static_cast<DWORD>(style), FALSE,
                             static_cast<DWORD>(::GetWindowLongPtr(hwnd, GWL_EXSTYLE)), dpi);
  const int width = frame.right - frame.left;
  const int height = frame.bottom - frame.top;
  MONITORINFO info{};
  info.cbSize = sizeof(info);
  int x = 0;
  int y = 0;
  if (::GetMonitorInfo(monitor, &info)) {
    const RECT& work = info.rcWork;
    x = work.left + std::max(0, static_cast<int>(work.right - work.left) - width) / 2;
    y = work.top + std::max(0, static_cast<int>(work.bottom - work.top) - height) / 2;
  }
  ::SetWindowPos(hwnd, nullptr, x, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
}

}  // namespace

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

  // Telepítő mód (--telepites, --frissites, --eltavolitas): kisebb, fix méretű ablak középen.
  const bool uninstall = wcsstr(command_line, L"--eltavolitas") != nullptr;
  const bool update = wcsstr(command_line, L"--frissites") != nullptr;
  const bool setup = uninstall || update || wcsstr(command_line, L"--telepites") != nullptr;
  FlutterWindow window(project);
  Win32Window::Point origin(10, 10);
  Win32Window::Size size(1360, 900);
  const wchar_t* title = L"Vela";
  if (setup) {
    // A forrás kódlapja nem biztos, hogy UTF-8: az ékezetes betűk Unicode-kóddal.
    title = uninstall ? L"Vela elt\u00e1vol\u00edt\u00f3"
            : update  ? L"Vela friss\u00edt\u00e9s"
                      : L"Vela telep\u00edt\u0151";
    size = Win32Window::Size(kSetupWidth, kSetupHeight);
  }
  if (!window.Create(title, origin, size)) {
    return EXIT_FAILURE;
  }
  if (setup) {
    FitSetupWindow(window.GetHandle());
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
