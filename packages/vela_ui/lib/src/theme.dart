import 'package:material_ui/material_ui.dart';

import 'vela_tokens.g.dart';

/// A téma színei a widgetfából: `context.vela.textSecondary`.
extension VelaThemeContext on BuildContext {
  VelaColorScheme get vela => Theme.of(this).extension<VelaColors>()?.scheme ?? VelaColorScheme.dark;
}

/// A [VelaColorScheme] a Material téma kiegészítéseként.
@immutable
final class VelaColors extends ThemeExtension<VelaColors> {
  const VelaColors(this.scheme);
  final VelaColorScheme scheme;

  @override
  VelaColors copyWith({VelaColorScheme? scheme}) => VelaColors(scheme ?? this.scheme);

  @override
  VelaColors lerp(VelaColors? other, double t) => t < 0.5 || other == null ? this : other;
}

/// A Vela Material témája a design tokenekből. Az 1.0 sötét; a világos 1.1-ben jön.
abstract final class VelaTheme {
  static ThemeData dark() => _build(VelaColorScheme.dark, Brightness.dark);

  static ThemeData _build(VelaColorScheme c, Brightness brightness) {
    final colors = ColorScheme(
      brightness: brightness,
      primary: c.actionPrimary,
      onPrimary: c.actionOnPrimary,
      secondary: c.actionAccent,
      onSecondary: c.actionOnAccent,
      error: c.statusDanger,
      onError: c.actionOnPrimary,
      surface: c.backgroundBase,
      onSurface: c.textPrimary,
      surfaceContainerLowest: c.backgroundBase,
      surfaceContainerLow: c.backgroundSidebar,
      surfaceContainer: c.backgroundCard,
      surfaceContainerHigh: c.backgroundPopover,
      surfaceContainerHighest: c.backgroundElevated,
      onSurfaceVariant: c.textSecondary,
      outline: c.borderStrong,
      outlineVariant: c.borderDefault,
    );
    TextStyle s(TextStyle t, Color color) => t.copyWith(color: color);
    final text = TextTheme(
      displayLarge: s(VelaTypography.hero, c.textPrimary),
      displayMedium: s(VelaTypography.display, c.textPrimary),
      headlineLarge: s(VelaTypography.h1, c.textPrimary),
      headlineMedium: s(VelaTypography.h2, c.textPrimary),
      titleLarge: s(VelaTypography.title, c.textPrimary),
      titleMedium: s(VelaTypography.titleSm, c.textPrimary),
      bodyLarge: s(VelaTypography.bodyLg, c.textPrimary),
      bodyMedium: s(VelaTypography.body, c.textPrimary),
      bodySmall: s(VelaTypography.bodySm, c.textSecondary),
      labelLarge: s(VelaTypography.body.copyWith(fontWeight: FontWeight.w500), c.textPrimary),
      labelMedium: s(VelaTypography.meta, c.textSecondary),
      labelSmall: s(VelaTypography.caption, c.textSecondary),
    );
    return ThemeData(
      useMaterial3: true,
      brightness: brightness,
      colorScheme: colors,
      scaffoldBackgroundColor: c.backgroundBase,
      canvasColor: c.backgroundBase,
      fontFamily: VelaTypography.uiFamily,
      fontFamilyFallback: VelaTypography.uiFallback,
      textTheme: text,
      dividerColor: c.borderDefault,
      dividerTheme: DividerThemeData(color: c.borderDefault, thickness: 1, space: 1),
      splashFactory: NoSplash.splashFactory,
      hoverColor: c.borderSubtle,
      focusColor: c.borderStrong,
      highlightColor: Colors.transparent,
      tooltipTheme: TooltipThemeData(
        waitDuration: VelaMotion.tooltipDelay,
        textStyle: VelaTypography.meta.copyWith(color: c.textPrimary),
        decoration: BoxDecoration(
          color: c.backgroundPopover,
          borderRadius: BorderRadius.circular(VelaRadius.control),
          border: Border.all(color: c.borderDefault),
        ),
      ),
      popupMenuTheme: PopupMenuThemeData(
        color: c.backgroundPopover,
        surfaceTintColor: Colors.transparent,
        elevation: 0,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(VelaRadius.card),
          side: BorderSide(color: c.borderDefault),
        ),
        textStyle: VelaTypography.body.copyWith(color: c.textPrimary),
      ),
      snackBarTheme: SnackBarThemeData(
        behavior: SnackBarBehavior.floating,
        backgroundColor: c.backgroundPopover,
        contentTextStyle: VelaTypography.body.copyWith(color: c.textPrimary),
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(VelaRadius.card),
          side: BorderSide(color: c.borderDefault),
        ),
        elevation: 0,
      ),
      scrollbarTheme: ScrollbarThemeData(
        thumbColor: WidgetStatePropertyAll(c.borderStrong),
        radius: const Radius.circular(VelaRadius.pill),
      ),
      extensions: [VelaColors(c)],
    );
  }
}
