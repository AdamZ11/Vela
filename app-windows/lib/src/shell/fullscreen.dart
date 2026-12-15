/// Teljes képernyő Windowson (a videóhoz): az ablak keret nélkül kitölti a monitort, majd
/// kilépéskor visszakapja a korábbi stílusát és helyét.
library;

import 'dart:ffi';

import 'package:ffi/ffi.dart';

final _user32 = DynamicLibrary.open('user32.dll');

final _findWindow = _user32.lookupFunction<IntPtr Function(Pointer<Utf16>, Pointer<Utf16>), int Function(Pointer<Utf16>, Pointer<Utf16>)>('FindWindowW');
final _getStyle = _user32.lookupFunction<IntPtr Function(IntPtr, Int32), int Function(int, int)>('GetWindowLongPtrW');
final _setStyle = _user32.lookupFunction<IntPtr Function(IntPtr, Int32, IntPtr), int Function(int, int, int)>('SetWindowLongPtrW');
final _getPlacement = _user32.lookupFunction<Int32 Function(IntPtr, Pointer<Uint8>), int Function(int, Pointer<Uint8>)>('GetWindowPlacement');
final _setPlacement = _user32.lookupFunction<Int32 Function(IntPtr, Pointer<Uint8>), int Function(int, Pointer<Uint8>)>('SetWindowPlacement');
final _monitorFromWindow = _user32.lookupFunction<IntPtr Function(IntPtr, Uint32), int Function(int, int)>('MonitorFromWindow');
final _getMonitorInfo = _user32.lookupFunction<Int32 Function(IntPtr, Pointer<Uint8>), int Function(int, Pointer<Uint8>)>('GetMonitorInfoW');
final _setWindowPos = _user32.lookupFunction<Int32 Function(IntPtr, IntPtr, Int32, Int32, Int32, Int32, Uint32), int Function(int, int, int, int, int, int, int)>(
  'SetWindowPos',
);

const _gwlStyle = -16;
const _wsOverlappedWindow = 0x00CF0000;
const _monitorNearest = 2;
const _swpNoOwnerZOrder = 0x0200;
const _swpFrameChanged = 0x0020;
const _placementSize = 44;

/// Az ablak teljes képernyős állapota.
class WindowFullscreen {
  WindowFullscreen._();

  static int? _savedStyle;
  static Pointer<Uint8>? _savedPlacement;

  static bool get active => _savedStyle != null;

  static int _window() {
    final cls = 'FLUTTER_RUNNER_WIN32_WINDOW'.toNativeUtf16();
    try {
      return _findWindow(cls, nullptr);
    } finally {
      calloc.free(cls);
    }
  }

  /// Be- vagy kikapcsolás. Tesztben (nincs Flutter-ablak) nem csinál semmit.
  static void set(bool on) {
    if (on == active) return;
    final hwnd = _window();
    if (hwnd == 0) return;
    if (on) {
      final placement = calloc<Uint8>(_placementSize);
      placement.cast<Uint32>().value = _placementSize;
      _getPlacement(hwnd, placement);
      _savedPlacement = placement;
      final style = _getStyle(hwnd, _gwlStyle);
      _savedStyle = style;
      final info = calloc<Uint8>(40);
      try {
        info.cast<Uint32>().value = 40;
        if (_getMonitorInfo(_monitorFromWindow(hwnd, _monitorNearest), info) == 0) return;
        final r = (info + 4).cast<Int32>();
        _setStyle(hwnd, _gwlStyle, style & ~_wsOverlappedWindow);
        _setWindowPos(hwnd, 0, r[0], r[1], r[2] - r[0], r[3] - r[1], _swpNoOwnerZOrder | _swpFrameChanged);
      } finally {
        calloc.free(info);
      }
    } else {
      _setStyle(hwnd, _gwlStyle, _savedStyle!);
      final placement = _savedPlacement;
      if (placement != null) {
        _setPlacement(hwnd, placement);
        calloc.free(placement);
      }
      _setWindowPos(hwnd, 0, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0004 | _swpNoOwnerZOrder | _swpFrameChanged);
      _savedStyle = null;
      _savedPlacement = null;
    }
  }
}
