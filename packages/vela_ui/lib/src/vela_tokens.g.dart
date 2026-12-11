// GENERÁLT FÁJL – ne szerkeszd kézzel. Forrás: design/tokens/vela.tokens.json, generátor: tools/tokens/generate.py
// ignore_for_file: public_member_api_docs

import 'dart:ui' show Color, FontFeature, FontWeight, Offset;

import 'package:flutter/animation.dart' show Cubic;
import 'package:flutter/painting.dart' show BoxShadow, TextStyle;

/// A Vela egy témájának színei. A sötét téma az 1.0 alapja, a világos 1.1-től.
final class VelaColorScheme {
  const VelaColorScheme({
    required this.backgroundBase,
    required this.backgroundSidebar,
    required this.backgroundCard,
    required this.backgroundPopover,
    required this.backgroundElevated,
    required this.textPrimary,
    required this.textSecondary,
    required this.textMuted,
    required this.textDisabled,
    required this.borderSubtle,
    required this.borderDefault,
    required this.borderStrong,
    required this.actionPrimary,
    required this.actionOnPrimary,
    required this.actionAccent,
    required this.actionAccentText,
    required this.actionOnAccent,
    required this.brandSail,
    required this.brandAmber,
    required this.brandCoral,
    required this.brandPink,
    required this.brandViolet,
    required this.qualityHires,
    required this.qualityDsd,
    required this.qualityCd,
    required this.qualityLossy,
    required this.statusSuccess,
    required this.statusSuccessText,
    required this.statusWarning,
    required this.statusDanger,
    required this.statusInfo,
    required this.playerWaveformRemaining,
    required this.playerPlayhead,
    required this.playerScrim,
    required this.playerOverlayPanel,
  });

  final Color backgroundBase;
  final Color backgroundSidebar;
  final Color backgroundCard;
  final Color backgroundPopover;
  final Color backgroundElevated;
  final Color textPrimary;
  final Color textSecondary;
  final Color textMuted;
  final Color textDisabled;
  final Color borderSubtle;
  final Color borderDefault;
  final Color borderStrong;
  final Color actionPrimary;
  final Color actionOnPrimary;
  final Color actionAccent;
  final Color actionAccentText;
  final Color actionOnAccent;
  final Color brandSail;
  final Color brandAmber;
  final Color brandCoral;
  final Color brandPink;
  final Color brandViolet;
  final Color qualityHires;
  final Color qualityDsd;
  final Color qualityCd;
  final Color qualityLossy;
  final Color statusSuccess;
  final Color statusSuccessText;
  final Color statusWarning;
  final Color statusDanger;
  final Color statusInfo;
  final Color playerWaveformRemaining;
  final Color playerPlayhead;
  final Color playerScrim;
  final Color playerOverlayPanel;

  static const dark = VelaColorScheme(
    backgroundBase: Color(0xFF0A0A0C),
    backgroundSidebar: Color(0xFF0C0C0E),
    backgroundCard: Color(0xFF111114),
    backgroundPopover: Color(0xFF1B1B1F),
    backgroundElevated: Color(0xFF2A2A2F),
    textPrimary: Color(0xFFF4F4F5),
    textSecondary: Color(0xFFA1A1AA),
    textMuted: Color(0xFF8A8A93),
    textDisabled: Color(0xFF52525B),
    borderSubtle: Color(0x0FFFFFFF),
    borderDefault: Color(0x14FFFFFF),
    borderStrong: Color(0x29FFFFFF),
    actionPrimary: Color(0xFFF4F4F5),
    actionOnPrimary: Color(0xFF0A0A0C),
    actionAccent: Color(0xFFF0C46A),
    actionAccentText: Color(0xFFF0C46A),
    actionOnAccent: Color(0xFF0A0A0C),
    brandSail: Color(0xFFF4F4F5),
    brandAmber: Color(0xFFF0C46A),
    brandCoral: Color(0xFFF5906B),
    brandPink: Color(0xFFEC6F9B),
    brandViolet: Color(0xFFA78BFA),
    qualityHires: Color(0xFFF0C46A),
    qualityDsd: Color(0xFFC4B5FD),
    qualityCd: Color(0xFFD4D4D8),
    qualityLossy: Color(0xFF8A8A93),
    statusSuccess: Color(0xFF4ADE80),
    statusSuccessText: Color(0xFF86EFAC),
    statusWarning: Color(0xFFFBBF77),
    statusDanger: Color(0xFFF87171),
    statusInfo: Color(0xFF60A5FA),
    playerWaveformRemaining: Color(0xFF3F3F46),
    playerPlayhead: Color(0xFFF4F4F5),
    playerScrim: Color(0x73000000),
    playerOverlayPanel: Color(0x990A0A0C),
  );

  static const light = VelaColorScheme(
    backgroundBase: Color(0xFFF7F7F8),
    backgroundSidebar: Color(0xFFF7F7F8),
    backgroundCard: Color(0xFFFFFFFF),
    backgroundPopover: Color(0xFFFFFFFF),
    backgroundElevated: Color(0xFFEDEDF0),
    textPrimary: Color(0xFF0A0A0C),
    textSecondary: Color(0xFF52525B),
    textMuted: Color(0xFF6B6B74),
    textDisabled: Color(0xFFA1A1AA),
    borderSubtle: Color(0x0F0A0A0C),
    borderDefault: Color(0x1A0A0A0C),
    borderStrong: Color(0x2E0A0A0C),
    actionPrimary: Color(0xFF0A0A0C),
    actionOnPrimary: Color(0xFFFFFFFF),
    actionAccent: Color(0xFFC7861A),
    actionAccentText: Color(0xFF8A5A00),
    actionOnAccent: Color(0xFF0A0A0C),
    brandSail: Color(0xFF0A0A0C),
    brandAmber: Color(0xFFC7861A),
    brandCoral: Color(0xFFE0663D),
    brandPink: Color(0xFFD04479),
    brandViolet: Color(0xFF7353DB),
    qualityHires: Color(0xFF8A5A00),
    qualityDsd: Color(0xFF6D28D9),
    qualityCd: Color(0xFF52525B),
    qualityLossy: Color(0xFF6B6B74),
    statusSuccess: Color(0xFF15803D),
    statusSuccessText: Color(0xFF15803D),
    statusWarning: Color(0xFFB45309),
    statusDanger: Color(0xFFB91C1C),
    statusInfo: Color(0xFF1D4ED8),
    playerWaveformRemaining: Color(0xFFD4D4D8),
    playerPlayhead: Color(0xFF0A0A0C),
    playerScrim: Color(0x73000000),
    playerOverlayPanel: Color(0x99FFFFFF),
  );

  /// A márkaspektrum színei a színátmenet sorrendjében.
  List<Color> get spectrum => [brandAmber, brandCoral, brandPink, brandViolet];
}

abstract final class VelaColorTokens {
  /// Állapot- és minőségcímke háttere: a szín ennyi átlátszatlansággal.
  static const double tintBackgroundAlpha = 0.1;
  static const double tintBorderAlpha = 0.35;
  static const List<double> spectrumStops = [0.0, 0.35, 0.7, 1.0];
  static const List<Color> moodNyugalom = [Color(0xFF0E7490), Color(0xFF0B1F3A)];
  static const List<Color> moodEnergia = [Color(0xFFF59E0B), Color(0xFFB4231F)];
  static const List<Color> moodFokusz = [Color(0xFF7C3AED), Color(0xFF1E1B4B)];
  static const List<Color> moodEsti = [Color(0xFFDB2777), Color(0xFF1E1035)];
  static const double coverBackgroundMaxLightness = 0.35;
  static const double coverBackgroundMaxSaturation = 0.7;
}

/// Betűcsaládok és szövegstílusok (szín nélkül: a színt a téma adja).
abstract final class VelaTypography {
  static const String displayFamily = 'Inter Display';
  static const List<String> displayFallback = ['Inter', 'Segoe UI Variable Display', 'Roboto', 'system-ui', 'sans-serif'];
  static const String uiFamily = 'Inter';
  static const List<String> uiFallback = ['Segoe UI Variable Text', 'Roboto', 'system-ui', 'sans-serif'];
  static const String monoFamily = 'JetBrains Mono';
  static const List<String> monoFallback = ['Consolas', 'ui-monospace', 'monospace'];

  static const TextStyle hero = TextStyle(fontFamily: displayFamily, fontFamilyFallback: displayFallback, fontSize: 56.0, fontWeight: FontWeight.w700, height: 1.05, letterSpacing: -1.8);
  static const TextStyle display = TextStyle(fontFamily: displayFamily, fontFamilyFallback: displayFallback, fontSize: 48.0, fontWeight: FontWeight.w700, height: 1.05, letterSpacing: -1.5);
  static const TextStyle h1 = TextStyle(fontFamily: displayFamily, fontFamilyFallback: displayFallback, fontSize: 36.0, fontWeight: FontWeight.w700, height: 1.1, letterSpacing: -1.0);
  static const TextStyle h2 = TextStyle(fontFamily: displayFamily, fontFamilyFallback: displayFallback, fontSize: 28.0, fontWeight: FontWeight.w700, height: 1.2, letterSpacing: -0.6);
  static const TextStyle title = TextStyle(fontFamily: uiFamily, fontFamilyFallback: uiFallback, fontSize: 22.0, fontWeight: FontWeight.w700, height: 1.25, letterSpacing: -0.3);
  static const TextStyle titleSm = TextStyle(fontFamily: uiFamily, fontFamilyFallback: uiFallback, fontSize: 18.0, fontWeight: FontWeight.w600, height: 1.3, letterSpacing: 0.0);
  static const TextStyle bodyLg = TextStyle(fontFamily: uiFamily, fontFamilyFallback: uiFallback, fontSize: 16.0, fontWeight: FontWeight.w400, height: 1.5, letterSpacing: 0.0);
  static const TextStyle body = TextStyle(fontFamily: uiFamily, fontFamilyFallback: uiFallback, fontSize: 14.0, fontWeight: FontWeight.w400, height: 1.5, letterSpacing: 0.0);
  static const TextStyle bodySm = TextStyle(fontFamily: uiFamily, fontFamilyFallback: uiFallback, fontSize: 13.0, fontWeight: FontWeight.w400, height: 1.45, letterSpacing: 0.0);
  static const TextStyle meta = TextStyle(fontFamily: uiFamily, fontFamilyFallback: uiFallback, fontSize: 12.0, fontWeight: FontWeight.w400, height: 1.4, letterSpacing: 0.0);
  static const TextStyle caption = TextStyle(fontFamily: uiFamily, fontFamilyFallback: uiFallback, fontSize: 11.0, fontWeight: FontWeight.w500, height: 1.3, letterSpacing: 0.0);
  static const TextStyle labelCaps = TextStyle(fontFamily: uiFamily, fontFamilyFallback: uiFallback, fontSize: 11.0, fontWeight: FontWeight.w500, height: 1.3, letterSpacing: 1.5);
  static const TextStyle mono = TextStyle(fontFamily: monoFamily, fontFamilyFallback: monoFallback, fontSize: 12.0, fontWeight: FontWeight.w500, height: 1.3, letterSpacing: 0.0, fontFeatures: [FontFeature.tabularFigures()]);
  /// Ezeket a stílusokat nagybetűsítve kell megjeleníteni: labelCaps.
  static const Set<String> uppercaseStyles = {'labelCaps'};
  /// Táblázatos számjegyek – minden időnél, számlálónál, táblázatban.
  static const List<FontFeature> tabularFigures = [FontFeature.tabularFigures()];
  static const double heroSizeMobile = 26.0;
  static const double displaySizeMobile = 30.0;
  static const double minReadableSize = 12.0;
}

/// Lekerekítések (px).
abstract final class VelaRadius {
  static const double chip = 4.0;
  static const double control = 8.0;
  static const double coverSmall = 6.0;
  static const double video = 10.0;
  static const double card = 12.0;
  static const double coverLarge = 12.0;
  static const double panel = 16.0;
  static const double sheet = 24.0;
  static const double pill = 999.0;
}

/// Térközök a 4 px-es rácson (px).
abstract final class VelaSpace {
  static const double s1 = 4.0;
  static const double s2 = 8.0;
  static const double s3 = 12.0;
  static const double s4 = 16.0;
  static const double s5 = 20.0;
  static const double s6 = 24.0;
  static const double s8 = 32.0;
  static const double s10 = 40.0;
  static const double s12 = 48.0;
}

/// Elrendezési méretek (px).
abstract final class VelaLayout {
  static const double sidebar = 240.0;
  static const double queuePanel = 400.0;
  static const double nowPlayingPanel = 380.0;
  static const double playerBarHeight = 80.0;
  static const double mobileTabbar = 82.0;
  static const double contentMax = 1360.0;
  static const double pageMarginDesktop = 40.0;
  static const double pageMarginTablet = 24.0;
  static const double pageMarginPhone = 20.0;
  static const double touchTarget = 44.0;
  static const double heroCoverMax = 440.0;
  static const double miniPlayerCompactWidth = 380.0;
  static const double miniPlayerCompactHeight = 96.0;
  static const double miniPlayerCardWidth = 300.0;
  static const double miniPlayerCardHeight = 470.0;
}

/// Töréspontok (logikai px, alsó határ).
abstract final class VelaBreakpoints {
  static const double phone = 0.0;
  static const double phoneLarge = 420.0;
  static const double tablet = 600.0;
  static const double desktopCompact = 900.0;
  static const double desktop = 1200.0;
  static const double desktopWide = 1440.0;
}

/// Ikonméretek és vonalvastagság.
abstract final class VelaIcon {
  static const double strokeWidth = 1.7;
  static const double sizeDense = 16.0;
  static const double sizeButton = 20.0;
  static const double sizeMain = 24.0;
  static const double featureMinSize = 14.0;
}

/// Árnyékok – csak lebegő elemeken.
abstract final class VelaElevation {
  static const List<BoxShadow> floating = [BoxShadow(color: Color(0x80000000), offset: Offset(0, 24.0), blurRadius: 60.0)];
  static const List<BoxShadow> hero = [BoxShadow(color: Color(0x99000000), offset: Offset(0, 40.0), blurRadius: 90.0)];
}

/// Mozgás: időtartamok, görbék, távolságok (design rendszer 6. fejezet).
abstract final class VelaMotion {
  static const Duration instant = Duration(milliseconds: 80);
  static const Duration fast = Duration(milliseconds: 120);
  static const Duration base = Duration(milliseconds: 200);
  static const Duration slow = Duration(milliseconds: 280);
  static const Duration page = Duration(milliseconds: 320);
  static const Duration slower = Duration(milliseconds: 480);
  static const Duration ambient = Duration(milliseconds: 1200);
  static const Duration coverBackgroundCrossfade = Duration(milliseconds: 600);
  static const Duration lyricsScroll = Duration(milliseconds: 420);
  static const Duration nowPlayingIndicatorCycle = Duration(milliseconds: 900);
  static const Duration connectHandoffMax = Duration(milliseconds: 600);
  static const Duration toastVisible = Duration(milliseconds: 4000);
  static const Duration toastUndoVisible = Duration(milliseconds: 6000);
  static const Duration tooltipDelay = Duration(milliseconds: 500);
  static const Duration automixDefaultCrossfade = Duration(seconds: 8);
  static const Cubic standard = Cubic(0.2, 0.0, 0.0, 1.0);
  static const Cubic enter = Cubic(0.05, 0.7, 0.1, 1.0);
  static const Cubic exit = Cubic(0.3, 0.0, 0.8, 0.15);
  static const Cubic spring = Cubic(0.3, 1.15, 0.6, 1.0);
  static const Cubic sine = Cubic(0.37, 0.0, 0.63, 1.0);
  static const double distanceXS = 4.0;
  static const double distanceSM = 8.0;
  static const double distanceMD = 16.0;
  static const double distanceLG = 24.0;
  static const double distanceXL = 48.0;
  static const Duration staggerList = Duration(milliseconds: 30);
  static const Duration staggerGrid = Duration(milliseconds: 40);
  static const int staggerMaxItems = 12;
  static const double scalePress = 0.97;
  /// Csökkentett mozgásnál az áttűnések felső határa; elmozdulás nincs.
  static const Duration reducedMotionMaxFade = Duration(milliseconds: 120);
}
