import 'dart:async';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';

import '../icons.dart';
import '../theme.dart';
import '../vela_tokens.g.dart';

/// Üvegkártya: áttetsző, elmosott háttér, finom keret (B – Borítófény).
class GlassPanel extends StatelessWidget {
  const GlassPanel({super.key, required this.child, this.padding = const EdgeInsets.all(VelaSpace.s5), this.radius = VelaRadius.panel, this.tint});

  final Widget child;
  final EdgeInsetsGeometry padding;
  final double radius;
  final Color? tint;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return ClipRRect(
      borderRadius: BorderRadius.circular(radius),
      child: BackdropFilter(
        filter: ui.ImageFilter.blur(sigmaX: 24, sigmaY: 24),
        child: Container(
          padding: padding,
          decoration: BoxDecoration(
            color: tint ?? const Color(0x8C0E0E12),
            borderRadius: BorderRadius.circular(radius),
            border: Border.all(color: c.borderSubtle),
          ),
          child: child,
        ),
      ),
    );
  }
}

/// A mező hibája („elnémuló hullám”): egy kis hangsáv a Vela színeiben elnémul, piros vonallá
/// lapul, mellette a szöveg. Új szövegnél újra lejátszódik.
class FieldErrorWave extends StatefulWidget {
  const FieldErrorWave(this.text, {super.key});
  final String text;

  @override
  State<FieldErrorWave> createState() => _FieldErrorWaveState();
}

class _FieldErrorWaveState extends State<FieldErrorWave> with SingleTickerProviderStateMixin {
  late final _c = AnimationController(vsync: this, duration: const Duration(milliseconds: 750));

  @override
  void initState() {
    super.initState();
    _start();
  }

  @override
  void didUpdateWidget(FieldErrorWave old) {
    super.didUpdateWidget(old);
    if (old.text != widget.text) _start();
  }

  void _start() {
    if (WidgetsBinding.instance.platformDispatcher.accessibilityFeatures.disableAnimations) {
      _c.value = 1;
    } else {
      _c.forward(from: 0);
    }
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Semantics(
      liveRegion: true,
      child: AnimatedBuilder(
        animation: _c,
        builder: (context, _) {
          final t = _c.value;
          final textT = Curves.easeOut.transform(((t - 0.4) / 0.47).clamp(0.0, 1.0));
          return Padding(
            padding: const EdgeInsets.only(top: VelaSpace.s2),
            child: Row(
              children: [
                CustomPaint(size: const Size(54, 16), painter: _WavePainter(t, c)),
                const SizedBox(width: 10),
                Expanded(
                  child: Opacity(
                    opacity: textT,
                    child: Transform.translate(
                      offset: Offset(-6 * (1 - textT), 0),
                      child: Text(widget.text, style: VelaTypography.meta.copyWith(color: const Color(0xFFFCA5A5))),
                    ),
                  ),
                ),
              ],
            ),
          );
        },
      ),
    );
  }
}

class _WavePainter extends CustomPainter {
  _WavePainter(this.t, this.c);
  final double t;
  final VelaColorScheme c;

  static const _points = [
    (1.0, 8.0), (5.0, 8.0), (8.0, 3.0), (11.0, 13.0), (14.0, 5.0), (17.0, 11.0), (20.0, 2.0), (23.0, 14.0), //
    (26.0, 6.0), (29.0, 10.0), (32.0, 4.0), (35.0, 12.0), (38.0, 7.0), (41.0, 9.0), (44.0, 8.0), (53.0, 8.0),
  ];

  @override
  void paint(Canvas canvas, Size size) {
    // 0–0,8: a hullám lelapul (0,6-nál már alig látszik), 0,67-től a piros vonal jön elő.
    final mute = Curves.easeInOutCubic.transform((t / 0.8).clamp(0.0, 1.0));
    final scale = mute < 0.6 ? 1 - mute / 0.6 * 0.85 : 0.15 * (1 - (mute - 0.6) / 0.4);
    final waveOpacity = mute < 0.6 ? 1.0 : 1 - (mute - 0.6) / 0.4;
    final lineOpacity = ((t - 0.67) / 0.27).clamp(0.0, 1.0);
    if (waveOpacity > 0) {
      final path = Path();
      for (final (i, (x, y)) in _points.indexed) {
        final yy = 8 + (y - 8) * scale;
        i == 0 ? path.moveTo(x, yy) : path.lineTo(x, yy);
      }
      final paint = Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.8
        ..strokeCap = StrokeCap.round
        ..strokeJoin = StrokeJoin.round
        ..shader = ui.Gradient.linear(
          Offset.zero,
          Offset(size.width, 0),
          [c.brandAmber, c.brandCoral, c.brandPink, c.brandViolet].map((x) => x.withValues(alpha: waveOpacity)).toList(),
          VelaColorTokens.spectrumStops,
        );
      canvas.drawPath(path, paint);
    }
    if (lineOpacity > 0) {
      canvas.drawLine(
        const Offset(1, 8),
        const Offset(53, 8),
        Paint()
          ..color = c.statusDanger.withValues(alpha: lineOpacity)
          ..strokeWidth = 1.8
          ..strokeCap = StrokeCap.round,
      );
    }
  }

  @override
  bool shouldRepaint(_WavePainter old) => old.t != t;
}

/// Beviteli mező címkével és hullámos hibával.
class VelaField extends StatefulWidget {
  const VelaField({
    super.key,
    required this.label,
    required this.controller,
    this.error,
    this.obscure = false,
    this.autofocus = false,
    this.hint,
    this.onSubmitted,
    this.onChanged,
    this.focusNode,
    this.keyboardType,
    this.autofillHints,
    this.mono = false,
    this.inputFormatters,
  });

  final String label;
  final TextEditingController controller;
  final String? error;
  final bool obscure;
  final bool autofocus;
  final String? hint;
  final ValueChanged<String>? onSubmitted;
  final ValueChanged<String>? onChanged;
  final FocusNode? focusNode;
  final TextInputType? keyboardType;
  final Iterable<String>? autofillHints;
  final bool mono;
  final List<TextInputFormatter>? inputFormatters;

  @override
  State<VelaField> createState() => _VelaFieldState();
}

class _VelaFieldState extends State<VelaField> {
  bool _shown = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final error = widget.error;
    OutlineInputBorder border(Color color, [double width = 1]) =>
        OutlineInputBorder(borderRadius: BorderRadius.circular(VelaRadius.control), borderSide: BorderSide(color: color, width: width));
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        Text(widget.label, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
        const SizedBox(height: VelaSpace.s2),
        TextField(
          controller: widget.controller,
          focusNode: widget.focusNode,
          autofocus: widget.autofocus,
          obscureText: widget.obscure && !_shown,
          keyboardType: widget.keyboardType,
          autofillHints: widget.autofillHints,
          inputFormatters: widget.inputFormatters,
          onSubmitted: widget.onSubmitted,
          onChanged: widget.onChanged,
          style: (widget.mono ? VelaTypography.mono.copyWith(fontSize: 14) : VelaTypography.body).copyWith(color: c.textPrimary),
          cursorColor: c.actionAccent,
          decoration: InputDecoration(
            isDense: true,
            hintText: widget.hint,
            hintStyle: VelaTypography.body.copyWith(color: c.textMuted),
            filled: true,
            fillColor: const Color(0x66000000),
            contentPadding: const EdgeInsets.symmetric(horizontal: VelaSpace.s3, vertical: 13),
            enabledBorder: border(error != null ? c.statusDanger.withValues(alpha: 0.7) : c.borderDefault),
            focusedBorder: border(error != null ? c.statusDanger : c.actionAccent, 1.4),
            suffixIcon: widget.obscure
                ? IconButton(
                    tooltip: _shown ? 'Jelszó elrejtése' : 'Jelszó megjelenítése',
                    onPressed: () => setState(() => _shown = !_shown),
                    icon: VelaSvgIcon(_shown ? VelaIcons.eyeOff : VelaIcons.eye, size: 18, color: c.textSecondary),
                  )
                : null,
          ),
        ),
        AnimatedSize(
          duration: VelaMotion.base,
          curve: VelaMotion.standard,
          alignment: Alignment.topCenter,
          child: error == null ? const SizedBox(width: double.infinity) : FieldErrorWave(error, key: ValueKey(error)),
        ),
      ],
    );
  }
}

/// Teljes szélességű gomb: fehér (elsődleges) vagy keretes.
class WideButton extends StatefulWidget {
  const WideButton({super.key, required this.label, this.onPressed, this.primary = true, this.icon, this.busy = false});

  final String label;
  final VoidCallback? onPressed;
  final bool primary;
  final VelaIcons? icon;
  final bool busy;

  @override
  State<WideButton> createState() => _WideButtonState();
}

class _WideButtonState extends State<WideButton> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final enabled = widget.onPressed != null && !widget.busy;
    final fg = widget.primary ? c.actionOnPrimary : c.textPrimary;
    final bg = widget.primary
        ? c.actionPrimary.withValues(alpha: enabled ? (_hover ? 0.9 : 1) : 0.5)
        : (_hover && enabled ? const Color(0x14FFFFFF) : const Color(0x33000000));
    return MouseRegion(
      cursor: enabled ? SystemMouseCursors.click : SystemMouseCursors.basic,
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: Semantics(
        button: true,
        enabled: enabled,
        label: widget.label,
        child: GestureDetector(
          onTap: enabled ? widget.onPressed : null,
          child: AnimatedContainer(
            duration: VelaMotion.fast,
            height: 44,
            decoration: BoxDecoration(
              color: bg,
              borderRadius: BorderRadius.circular(VelaRadius.control),
              border: widget.primary ? null : Border.all(color: c.borderDefault),
            ),
            alignment: Alignment.center,
            child: widget.busy
                ? SizedBox.square(dimension: 18, child: CircularProgressIndicator(strokeWidth: 2, color: fg))
                : Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      if (widget.icon != null) ...[VelaSvgIcon(widget.icon!, size: 18, color: fg), const SizedBox(width: VelaSpace.s2)],
                      Flexible(
                        child: Text(widget.label, overflow: TextOverflow.ellipsis, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: fg)),
                      ),
                    ],
                  ),
          ),
        ),
      ),
    );
  }
}

/// Szűrőgombok egy sorban („Összes, Hi-Res, DSD…”); a kiválasztott fehér.
class FilterChips<T> extends StatelessWidget {
  const FilterChips({super.key, required this.options, required this.selected, required this.onSelected});

  final List<(T, String)> options;
  final T selected;
  final ValueChanged<T> onSelected;

  @override
  Widget build(BuildContext context) {
    return Wrap(
      spacing: VelaSpace.s2,
      runSpacing: VelaSpace.s2,
      children: [
        for (final (value, label) in options) _Chip(label: label, selected: value == selected, onTap: () => onSelected(value)),
      ],
    );
  }
}

class _Chip extends StatefulWidget {
  const _Chip({required this.label, required this.selected, required this.onTap, this.count});
  final String label;
  final bool selected;
  final VoidCallback onTap;
  final int? count;

  @override
  State<_Chip> createState() => _ChipState();
}

class _ChipState extends State<_Chip> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final fg = widget.selected ? c.actionOnPrimary : c.textPrimary;
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: Semantics(
        button: true,
        selected: widget.selected,
        label: widget.label,
        child: GestureDetector(
          onTap: widget.onTap,
          child: AnimatedContainer(
            duration: VelaMotion.fast,
            height: 34,
            padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s4),
            decoration: BoxDecoration(
              color: widget.selected ? c.actionPrimary : (_hover ? const Color(0x24FFFFFF) : const Color(0x14FFFFFF)),
              borderRadius: BorderRadius.circular(VelaRadius.pill),
              border: Border.all(color: widget.selected ? Colors.transparent : c.borderDefault),
            ),
            // Csak függőlegesen középre: a gomb a felirat szélességét veszi fel.
            child: Center(
              widthFactor: 1,
              child: Text.rich(
                TextSpan(children: [
                  TextSpan(text: widget.label),
                  if (widget.count != null) TextSpan(text: '  ${widget.count}', style: VelaTypography.meta.copyWith(color: fg.withValues(alpha: 0.6))),
                ]),
                style: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w500, color: fg),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Fülek számlálóval (a keresés teljes oldala).
class CountTabs<T> extends StatelessWidget {
  const CountTabs({super.key, required this.options, required this.selected, required this.onSelected});

  final List<(T, String, int)> options;
  final T selected;
  final ValueChanged<T> onSelected;

  @override
  Widget build(BuildContext context) => Wrap(
        spacing: VelaSpace.s2,
        runSpacing: VelaSpace.s2,
        children: [
          for (final (value, label, count) in options)
            _Chip(label: label, count: count, selected: value == selected, onTap: () => onSelected(value)),
        ],
      );
}

/// Kapcsoló több lehetőséggel (Beállítások: „A DAC-on / Szoftveres”).
class Segmented<T> extends StatelessWidget {
  const Segmented({super.key, required this.options, required this.selected, this.onSelected});

  final List<(T, String)> options;
  final T selected;
  final ValueChanged<T>? onSelected;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Container(
      padding: const EdgeInsets.all(3),
      decoration: BoxDecoration(color: const Color(0x4D000000), borderRadius: BorderRadius.circular(VelaRadius.control), border: Border.all(color: c.borderSubtle)),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          for (final (value, label) in options)
            Semantics(
              button: true,
              selected: value == selected,
              child: GestureDetector(
                onTap: onSelected == null ? null : () => onSelected!(value),
                child: MouseRegion(
                  cursor: onSelected == null ? SystemMouseCursors.basic : SystemMouseCursors.click,
                  child: AnimatedContainer(
                    duration: VelaMotion.fast,
                    padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s3, vertical: 7),
                    decoration: BoxDecoration(
                      color: value == selected ? const Color(0x2EFFFFFF) : Colors.transparent,
                      borderRadius: BorderRadius.circular(6),
                    ),
                    child: Text(
                      label,
                      style: VelaTypography.bodySm.copyWith(
                        fontWeight: value == selected ? FontWeight.w600 : FontWeight.w400,
                        color: value == selected ? c.textPrimary : c.textSecondary,
                      ),
                    ),
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }
}

// Sziget: felugró üzenet a képernyő tetején, középen; egyszerre egy látszik.

enum ToastTone { ok, info, warn, error }

@immutable
final class ToastData {
  const ToastData(this.id, this.text, {this.detail, this.tone = ToastTone.ok, this.actionLabel, this.action});
  final int id;
  final String text;
  final String? detail;
  final ToastTone tone;
  final String? actionLabel;
  final VoidCallback? action;

  /// A hiba marad, amíg be nem zárják; a visszavonható művelet tovább látszik.
  Duration? get visible => switch (tone) {
        ToastTone.error => null,
        _ when action != null => VelaMotion.toastUndoVisible,
        ToastTone.warn => const Duration(seconds: 8),
        _ => VelaMotion.toastVisible,
      };
}

final toastProvider = NotifierProvider<ToastController, ToastData?>(ToastController.new);

class ToastController extends Notifier<ToastData?> {
  var _id = 0;
  Timer? _timer;

  @override
  ToastData? build() {
    ref.onDispose(() => _timer?.cancel());
    return null;
  }

  void show(String text, {String? detail, ToastTone tone = ToastTone.ok, String? actionLabel, VoidCallback? action}) {
    _timer?.cancel();
    final t = ToastData(++_id, text, detail: detail, tone: tone, actionLabel: actionLabel, action: action);
    state = t;
    final d = t.visible;
    if (d != null) _timer = Timer(d, () => close(t.id));
  }

  void close([int? id]) {
    if (id != null && state?.id != id) return;
    _timer?.cancel();
    state = null;
  }
}

/// A sziget helye: az app tetején, középen.
class ToastHost extends ConsumerWidget {
  const ToastHost({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final t = ref.watch(toastProvider);
    return Align(
      alignment: Alignment.topCenter,
      child: Padding(
        padding: const EdgeInsets.only(top: VelaSpace.s3),
        child: AnimatedSwitcher(
          duration: VelaMotion.slow,
          switchInCurve: VelaMotion.spring,
          switchOutCurve: VelaMotion.exit,
          transitionBuilder: (child, a) => FadeTransition(
            opacity: a,
            child: ScaleTransition(scale: Tween(begin: 0.85, end: 1.0).animate(a), child: child),
          ),
          child: t == null ? const SizedBox(key: ValueKey(0)) : _Island(key: ValueKey(t.id), data: t),
        ),
      ),
    );
  }
}

class _Island extends ConsumerWidget {
  const _Island({super.key, required this.data});
  final ToastData data;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final (icon, color) = switch (data.tone) {
      ToastTone.ok => (VelaIcons.check, c.statusSuccess),
      ToastTone.info => (VelaIcons.info, c.statusInfo),
      ToastTone.warn => (VelaIcons.warning, c.statusWarning),
      ToastTone.error => (VelaIcons.warning, c.statusDanger),
    };
    final controller = ref.read(toastProvider.notifier);
    return Material(
      type: MaterialType.transparency,
      child: Semantics(
      liveRegion: true,
      child: Container(
        constraints: const BoxConstraints(maxWidth: 640),
        padding: const EdgeInsets.fromLTRB(VelaSpace.s2, VelaSpace.s2, VelaSpace.s3, VelaSpace.s2),
        decoration: BoxDecoration(
          color: const Color(0xF20B0B0E),
          borderRadius: BorderRadius.circular(VelaRadius.pill),
          border: Border.all(color: c.borderDefault),
          boxShadow: VelaElevation.floating,
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Container(
              width: 28,
              height: 28,
              decoration: BoxDecoration(shape: BoxShape.circle, color: color.withValues(alpha: 0.15), border: Border.all(color: color.withValues(alpha: 0.5))),
              alignment: Alignment.center,
              child: VelaSvgIcon(icon, size: 15, color: color),
            ),
            const SizedBox(width: VelaSpace.s3),
            Flexible(
              child: Text.rich(
                TextSpan(children: [
                  TextSpan(text: data.text, style: const TextStyle(fontWeight: FontWeight.w600)),
                  if (data.detail != null) TextSpan(text: ' ${data.detail}', style: TextStyle(color: c.textSecondary)),
                ]),
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
                style: VelaTypography.bodySm.copyWith(color: c.textPrimary),
              ),
            ),
            if (data.action != null) ...[
              const SizedBox(width: VelaSpace.s3),
              TextButton(
                onPressed: () {
                  controller.close(data.id);
                  data.action!();
                },
                style: TextButton.styleFrom(
                  backgroundColor: const Color(0x1FFFFFFF),
                  foregroundColor: c.textPrimary,
                  shape: const StadiumBorder(),
                  padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s3),
                  minimumSize: const Size(0, 30),
                ),
                child: Text(data.actionLabel ?? 'Visszavonás', style: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w600)),
              ),
            ],
            const SizedBox(width: VelaSpace.s1),
            IconButton(
              tooltip: 'Bezárás',
              visualDensity: VisualDensity.compact,
              onPressed: () => controller.close(data.id),
              icon: VelaSvgIcon(VelaIcons.close, size: 14, color: c.textMuted),
            ),
          ],
        ),
      ),
      ),
    );
  }
}

/// Kis négyzetes borító helyőrzővel.
class CoverBox extends StatelessWidget {
  const CoverBox({super.key, required this.image, required this.size, this.radius = VelaRadius.coverSmall, this.shadow = false});

  final ImageProvider? image;
  final double size;
  final double radius;
  final bool shadow;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final placeholder = DecoratedBox(
      decoration: BoxDecoration(
        gradient: const LinearGradient(begin: Alignment.topLeft, end: Alignment.bottomRight, colors: [Color(0xFF1F2430), Color(0xFF0F1117)]),
        borderRadius: BorderRadius.circular(radius),
      ),
      child: Center(child: VelaSvgIcon(VelaIcons.disc, size: size * 0.32, color: c.textMuted.withValues(alpha: 0.5))),
    );
    return Container(
      width: size,
      height: size,
      decoration: BoxDecoration(borderRadius: BorderRadius.circular(radius), boxShadow: shadow ? VelaElevation.floating : null),
      clipBehavior: Clip.antiAlias,
      child: image == null
          ? placeholder
          : Image(
              image: image!,
              fit: BoxFit.cover,
              gaplessPlayback: true,
              filterQuality: FilterQuality.medium,
              // Ami a hálózatról érkezik, finoman tűnik be a helyőrző fölött (nem „pattan”).
              frameBuilder: (context, child, frame, sync) => sync
                  ? child
                  : Stack(fit: StackFit.expand, children: [
                      placeholder,
                      AnimatedOpacity(opacity: frame == null ? 0 : 1, duration: const Duration(milliseconds: 180), curve: Curves.easeOut, child: child),
                    ]),
              errorBuilder: (_, _, _) => placeholder,
            ),
    );
  }
}

/// Állapotjelző pont (zöld: online / bit-perfect, piros: nincs kapcsolat).
class StatusDot extends StatelessWidget {
  const StatusDot({super.key, required this.color, this.size = 8});
  final Color color;
  final double size;

  @override
  Widget build(BuildContext context) => Container(
        width: size,
        height: size,
        decoration: BoxDecoration(shape: BoxShape.circle, color: color, boxShadow: [BoxShadow(color: color.withValues(alpha: 0.6), blurRadius: 6)]),
      );
}

/// Idő ezredmásodpercből: `4:58`, `1:02:13`.
String formatDurationMs(int? ms) {
  if (ms == null) return '';
  final d = Duration(milliseconds: ms);
  final h = d.inHours;
  final m = d.inMinutes.remainder(60);
  final s = d.inSeconds.remainder(60).toString().padLeft(2, '0');
  return h > 0 ? '$h:${m.toString().padLeft(2, '0')}:$s' : '$m:$s';
}

/// Hosszabb idő szövegesen: „52 perc”, „1 óra 12 perc”.
String formatLongDuration(int ms) {
  if (ms < 60000) return '${(ms / 1000).round()} mp';
  final m = (ms / 60000).round();
  if (m < 60) return '$m perc';
  final h = m ~/ 60;
  final r = m % 60;
  return r == 0 ? '$h óra' : '$h óra $r perc';
}

/// A szóló szám jele: három mozgó hangoszlop (szünetben áll).
class PlayingBars extends StatefulWidget {
  const PlayingBars({super.key, required this.playing, this.color});
  final bool playing;
  final Color? color;

  @override
  State<PlayingBars> createState() => _PlayingBarsState();
}

class _PlayingBarsState extends State<PlayingBars> with SingleTickerProviderStateMixin {
  late final _c = AnimationController(vsync: this, duration: VelaMotion.nowPlayingIndicatorCycle);

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _sync();
  }

  @override
  void didUpdateWidget(PlayingBars old) {
    super.didUpdateWidget(old);
    _sync();
  }

  void _sync() {
    final reduce = MediaQuery.maybeDisableAnimationsOf(context) ?? false;
    if (widget.playing && !reduce) {
      if (!_c.isAnimating) _c.repeat();
    } else {
      _c.stop();
    }
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final color = widget.color ?? context.vela.actionAccentText;
    return Semantics(
      label: widget.playing ? 'Most szól' : 'Szünetel',
      child: AnimatedBuilder(
        animation: _c,
        builder: (context, _) => SizedBox(
          width: 14,
          height: 12,
          child: Row(
            mainAxisAlignment: MainAxisAlignment.spaceBetween,
            crossAxisAlignment: CrossAxisAlignment.end,
            children: [
              for (var i = 0; i < 3; i++)
                Container(
                  width: 3,
                  height: 3 + 9 * (0.5 + 0.5 * math.sin((_c.value + i * 0.3) * 2 * math.pi)).abs() * (widget.playing ? 1 : 0.4),
                  decoration: BoxDecoration(color: color, borderRadius: BorderRadius.circular(1)),
                ),
            ],
          ),
        ),
      ),
    );
  }
}

/// Üres állapot: a Vela jel szaggatott rajza, cím, szöveg, gomb.
class EmptyNote extends StatelessWidget {
  const EmptyNote({super.key, required this.title, required this.text, this.action});
  final String title;
  final String text;
  final Widget? action;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Center(
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 48, horizontal: 24),
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 460),
          child: Column(mainAxisSize: MainAxisSize.min, children: [
            CustomPaint(size: const Size(96, 80), painter: _DashedMark(c.textMuted)),
            const SizedBox(height: VelaSpace.s6),
            Text(title, textAlign: TextAlign.center, style: VelaTypography.h2.copyWith(color: c.textPrimary)),
            const SizedBox(height: VelaSpace.s2),
            Text(text, textAlign: TextAlign.center, style: VelaTypography.body.copyWith(color: c.textSecondary)),
            if (action != null) ...[const SizedBox(height: VelaSpace.s5), action!],
          ]),
        ),
      ),
    );
  }
}

class _DashedMark extends CustomPainter {
  _DashedMark(this.color);
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final p = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2
      ..strokeCap = StrokeCap.round;
    final s = size.width / 52;
    Path tr(Path path) => path.transform(Matrix4.diagonal3Values(s, s, 1).storage);
    final sail = tr(Path()
      ..moveTo(4, 2)
      ..lineTo(25, 46)
      ..lineTo(25, 10)
      ..close());
    _dash(canvas, sail, p);
    final bars = [(31.0, 9.2, 32.6), (36.5, 7.1, 23.2), (42.0, 5.1, 13.7), (47.5, 3.0, 4.3)];
    for (final (x, y, h) in bars) {
      _dash(canvas, tr(Path()..addRRect(RRect.fromRectAndRadius(Rect.fromLTWH(x, y, 4, h), const Radius.circular(2)))), p);
    }
  }

  void _dash(Canvas canvas, Path path, Paint p) {
    for (final m in path.computeMetrics()) {
      for (var d = 0.0; d < m.length; d += 9) {
        canvas.drawPath(m.extractPath(d, math.min(d + 5, m.length)), p);
      }
    }
  }

  @override
  bool shouldRepaint(_DashedMark old) => old.color != color;
}

/// A „Kedvenc dalok” borítója: rózsaszín–lila színátmenet, szív.
class HeartTile extends StatelessWidget {
  const HeartTile({super.key, required this.size, this.radius = VelaRadius.card});
  final double size;
  final double radius;

  @override
  Widget build(BuildContext context) => Container(
        width: size,
        height: size,
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(radius),
          gradient: const LinearGradient(begin: Alignment.topLeft, end: Alignment.bottomRight, colors: [Color(0xFFEC6F9B), Color(0xFFA78BFA)]),
        ),
        alignment: Alignment.center,
        child: VelaSvgIcon(VelaIcons.heartFilled, size: (size * 0.38).roundToDouble(), color: Colors.white),
      );
}
