import 'package:desktop_drop/desktop_drop.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../open_files.dart';
import 'cover_background.dart';
import 'empty_state.dart';
import 'file_details.dart';
import 'top_bar.dart';
import 'track_panel.dart';

/// A „Most szól” képernyő (képernyőterv: Windows app 03 – most szól, jelúttal).
class NowPlayingPage extends ConsumerStatefulWidget {
  const NowPlayingPage({super.key, this.onClose});

  /// A zenetárból megnyitva: a lefelé nyíl (és az Esc) ezzel zár be.
  final VoidCallback? onClose;

  @override
  ConsumerState<NowPlayingPage> createState() => _NowPlayingPageState();
}

class _NowPlayingPageState extends ConsumerState<NowPlayingPage> {
  bool _dragging = false;

  @override
  Widget build(BuildContext context) {
    ref.listen(playerProvider.select((s) => s.notice), (_, notice) {
      if (notice == null) return;
      // A lejátszósáv fölött: alul a vezérlőit takarná.
      final side = ((MediaQuery.sizeOf(context).width - 560) / 2).clamp(16.0, double.infinity);
      ScaffoldMessenger.of(context)
        ..hideCurrentSnackBar()
        ..showSnackBar(SnackBar(
          content: Text(notice.text),
          duration: VelaMotion.toastVisible,
          behavior: SnackBarBehavior.floating,
          margin: EdgeInsets.fromLTRB(side, 0, side, 120),
        ));
    });
    final item = ref.watch(playerProvider.select((s) => s.current));
    final hasQueue = ref.watch(playerProvider.select((s) => s.hasQueue));
    final color = ref.watch(queueItemColorProvider(item));
    final player = ref.read(playerProvider.notifier);

    return CallbackShortcuts(
      bindings: {
        const SingleActivator(LogicalKeyboardKey.space): player.togglePlay,
        const SingleActivator(LogicalKeyboardKey.mediaPlayPause): player.togglePlay,
        const SingleActivator(LogicalKeyboardKey.arrowRight): () => player.seekRelative(const Duration(seconds: 10)),
        const SingleActivator(LogicalKeyboardKey.arrowLeft): () => player.seekRelative(const Duration(seconds: -10)),
        const SingleActivator(LogicalKeyboardKey.arrowRight, control: true): player.next,
        const SingleActivator(LogicalKeyboardKey.arrowLeft, control: true): player.previous,
        const SingleActivator(LogicalKeyboardKey.mediaTrackNext): player.next,
        const SingleActivator(LogicalKeyboardKey.mediaTrackPrevious): player.previous,
        const SingleActivator(LogicalKeyboardKey.keyO, control: true): () => pickFiles(ref),
        const SingleActivator(LogicalKeyboardKey.keyI): () {
          if (ref.read(playerProvider).current != null) showFileDetails(context);
        },
        if (widget.onClose != null) const SingleActivator(LogicalKeyboardKey.escape): widget.onClose!,
      },
      child: Focus(
        autofocus: true,
        child: Scaffold(
          backgroundColor: const Color(0xFF08080A),
          body: DropTarget(
            onDragEntered: (_) => setState(() => _dragging = true),
            onDragExited: (_) => setState(() => _dragging = false),
            onDragDone: (detail) {
              setState(() => _dragging = false);
              player.openPaths([for (final f in detail.files) f.path], append: hasQueue);
            },
            child: Stack(
              fit: StackFit.expand,
              children: [
                CoverBackground(color: color),
                if (item == null)
                  Padding(padding: const EdgeInsets.all(40), child: _Page(empty: true, onClose: widget.onClose))
                else
                  _Page(empty: false, onClose: widget.onClose),
                IgnorePointer(child: _DropHint(visible: _dragging, append: hasQueue)),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _Page extends ConsumerWidget {
  const _Page({required this.empty, this.onClose});
  final bool empty;
  final VoidCallback? onClose;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    if (empty) {
      return Column(children: [TopBar(onClose: onClose), const Expanded(child: EmptyState())]);
    }
    final item = ref.watch(playerProvider.select((s) => s.current))!;
    final error = ref.watch(playerProvider.select((s) => s.outputError));
    return Padding(
      padding: const EdgeInsets.fromLTRB(VelaLayout.pageMarginDesktop, VelaSpace.s4, VelaLayout.pageMarginDesktop, VelaSpace.s6),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          TopBar(onClose: onClose),
          if (error != null) ...[const SizedBox(height: VelaSpace.s4), _OutputErrorBanner(message: error)],
          const SizedBox(height: VelaSpace.s3),
          Expanded(child: TrackPanel(item: item)),
        ],
      ),
    );
  }
}

/// A kimenet hibája (pl. kihúzták a DAC-ot): a lejátszás szünetel, folytatható.
class _OutputErrorBanner extends ConsumerWidget {
  const _OutputErrorBanner({required this.message});
  final String message;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s5, vertical: VelaSpace.s3),
      decoration: BoxDecoration(
        color: c.statusWarning.withValues(alpha: VelaColorTokens.tintBackgroundAlpha),
        border: Border.all(color: c.statusWarning.withValues(alpha: VelaColorTokens.tintBorderAlpha)),
        borderRadius: BorderRadius.circular(VelaRadius.card),
      ),
      child: Row(
        children: [
          VelaSvgIcon(VelaIcons.dac, size: 18, color: c.statusWarning),
          const SizedBox(width: VelaSpace.s3),
          Expanded(
            child: Text('$message A lejátszás szünetel.', style: VelaTypography.bodySm.copyWith(color: c.statusWarning)),
          ),
          const SizedBox(width: VelaSpace.s3),
          PillButton(label: 'Folytatás', onPressed: ref.read(playerProvider.notifier).togglePlay),
        ],
      ),
    );
  }
}

class _DropHint extends StatelessWidget {
  const _DropHint({required this.visible, required this.append});
  final bool visible;
  final bool append;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    return AnimatedOpacity(
      opacity: visible ? 1 : 0,
      duration: VelaMotion.fast,
      child: Container(
        margin: const EdgeInsets.all(VelaSpace.s4),
        decoration: BoxDecoration(
          color: c.playerScrim,
          border: Border.all(color: c.actionAccent, width: 2),
          borderRadius: BorderRadius.circular(VelaRadius.panel),
        ),
        alignment: Alignment.center,
        child: Text(
          append ? 'Engedd el: a sor végére kerül' : 'Engedd el a lejátszáshoz',
          style: Theme.of(context).textTheme.headlineMedium?.copyWith(color: c.actionAccentText),
        ),
      ),
    );
  }
}
