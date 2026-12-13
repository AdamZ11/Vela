import 'package:material_ui/material_ui.dart';

import '../icons.dart';
import '../theme.dart';
import '../vela_tokens.g.dart';

/// Húzással rendezhető sorok: a fogantyúval megfogott sor helyét borostyánszínű vonal jelzi.
/// A sorokat az [itemBuilder] adja; a fogantyút a kapott widgettel kell a sorba tenni.
class ReorderList extends StatefulWidget {
  const ReorderList({super.key, required this.itemCount, required this.itemBuilder, required this.onMove, this.itemKey});

  final int itemCount;

  /// `handle`: a fogantyú (ezzel indul a húzás).
  final Widget Function(BuildContext context, int index, Widget handle) itemBuilder;

  /// [from]-ról [to]-ra (a [to] az áthelyezés utáni hely).
  final void Function(int from, int to) onMove;
  final Key Function(int index)? itemKey;

  @override
  State<ReorderList> createState() => _ReorderListState();
}

class _ReorderListState extends State<ReorderList> {
  int? _dragging;

  /// Hová kerülne: a vonal ennyiedik sor elé (a végén: az utolsó után).
  int? _gap;

  void _hover(int index, Offset global, BuildContext row) {
    final box = row.findRenderObject() as RenderBox?;
    if (box == null) return;
    final y = box.globalToLocal(global).dy;
    final gap = y < box.size.height / 2 ? index : index + 1;
    if (gap != _gap) setState(() => _gap = gap);
  }

  void _reset() {
    if (_dragging != null || _gap != null) {
      setState(() {
        _dragging = null;
        _gap = null;
      });
    }
  }

  void _drop(int from) {
    final gap = _gap;
    setState(() {
      _dragging = null;
      _gap = null;
    });
    if (gap == null) return;
    final to = gap > from ? gap - 1 : gap;
    if (to != from) widget.onMove(from, to);
  }

  @override
  Widget build(BuildContext context) {
    final amber = context.vela.brandAmber;
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      for (var i = 0; i < widget.itemCount; i++)
        KeyedSubtree(
          key: widget.itemKey?.call(i) ?? ValueKey(i),
          child: LayoutBuilder(builder: (context, box) {
            final row = widget.itemBuilder(
              context,
              i,
              _Handle(
                index: i,
                width: box.maxWidth,
                rowBuilder: () => widget.itemBuilder(context, i, const SizedBox(width: 24)),
                onStart: () => setState(() => _dragging = i),
                onEnd: _reset,
              ),
            );
            return DragTarget<int>(
              onWillAcceptWithDetails: (_) => true,
              onMove: (d) => _hover(i, d.offset, context),
              onAcceptWithDetails: (d) => _drop(d.data),
              builder: (context, _, _) => Stack(clipBehavior: Clip.none, children: [
                Opacity(opacity: _dragging == i ? 0.35 : 1, child: row),
                if (_dragging != null && _gap == i) _Line(color: amber, top: true),
                if (_dragging != null && _gap == i + 1 && i == widget.itemCount - 1) _Line(color: amber, top: false),
              ]),
            );
          }),
        ),
    ]);
  }
}

class _Line extends StatelessWidget {
  const _Line({required this.color, required this.top});
  final Color color;
  final bool top;

  @override
  Widget build(BuildContext context) => Positioned(
        left: 8,
        right: 8,
        top: top ? -1 : null,
        bottom: top ? null : -1,
        height: 2,
        child: IgnorePointer(
          child: DecoratedBox(
            decoration: BoxDecoration(color: color, borderRadius: BorderRadius.circular(1), boxShadow: [BoxShadow(color: color.withValues(alpha: 0.6), blurRadius: 6)]),
          ),
        ),
      );
}

class _Handle extends StatelessWidget {
  const _Handle({required this.index, required this.width, required this.rowBuilder, required this.onStart, required this.onEnd});
  final int index;
  final double width;
  final Widget Function() rowBuilder;
  final VoidCallback onStart;
  final VoidCallback onEnd;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return Draggable<int>(
      data: index,
      axis: Axis.vertical,
      dragAnchorStrategy: pointerDragAnchorStrategy,
      onDragStarted: onStart,
      onDraggableCanceled: (_, _) => onEnd(),
      onDragEnd: (_) => onEnd(),
      feedback: Transform.translate(
        offset: const Offset(-24, -28),
        child: Material(
          color: Colors.transparent,
          child: Container(
            width: width,
            decoration: BoxDecoration(color: const Color(0xE618181E), borderRadius: BorderRadius.circular(VelaRadius.control), boxShadow: VelaElevation.floating),
            child: rowBuilder(),
          ),
        ),
      ),
      child: MouseRegion(
        cursor: SystemMouseCursors.grab,
        child: Semantics(
          label: 'Áthelyezés húzással',
          child: SizedBox(width: 24, height: 40, child: Center(child: VelaSvgIcon(VelaIcons.dragHandle, size: 16, color: c.textMuted))),
        ),
      ),
    );
  }
}
