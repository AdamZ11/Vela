import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_ui/vela_ui.dart';

import '../server/covers.dart';
import '../ui/widgets.dart';
import 'data.dart';

/// Lista borítója: négy album borítója 2 × 2-ben (kevesebbnél az első egészben).
class CoverMosaic extends ConsumerWidget {
  const CoverMosaic({super.key, required this.covers, required this.size, this.radius = VelaRadius.card, this.shadow = false});
  final List<String> covers;
  final double size;
  final double radius;
  final bool shadow;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    if (covers.length < 4) {
      return CoverBox(image: ref.watch(coverImageProvider((covers.firstOrNull, size > 120 ? 512 : 128))), size: size, radius: radius, shadow: shadow);
    }
    final px = size > 120 ? 256 : 64;
    final half = size / 2;
    return Container(
      width: size,
      height: size,
      decoration: BoxDecoration(borderRadius: BorderRadius.circular(radius), boxShadow: shadow ? VelaElevation.floating : null),
      clipBehavior: Clip.antiAlias,
      child: Wrap(children: [
        for (final c in covers.take(4)) CoverBox(image: ref.watch(coverImageProvider((c, px))), size: half, radius: 0),
      ]),
    );
  }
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

/// Üvegpanel párbeszédablakban (új lista, átnevezés, törlés megerősítése).
Future<T?> showGlassDialog<T>(BuildContext context, Widget child) => showDialog<T>(
      context: context,
      barrierColor: const Color(0x80000000),
      builder: (context) => Dialog(
        backgroundColor: Colors.transparent,
        elevation: 0,
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 460),
          child: GlassPanel(radius: 22, padding: const EdgeInsets.all(26), tint: const Color(0xD116161C), child: child),
        ),
      ),
    );

/// Kerek gomb a párbeszédablakok aljára: fehér (elsődleges) vagy keretes.
class DialogButton extends StatelessWidget {
  const DialogButton({super.key, required this.label, this.onPressed, this.primary = false, this.danger = false, this.busy = false});
  final String label;
  final VoidCallback? onPressed;
  final bool primary;
  final bool danger;
  final bool busy;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final style = primary
        ? FilledButton.styleFrom(
            backgroundColor: danger ? c.statusDanger : c.actionPrimary,
            foregroundColor: danger ? Colors.white : c.actionOnPrimary,
            shape: const StadiumBorder(),
            padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s5, vertical: VelaSpace.s3),
          )
        : OutlinedButton.styleFrom(
            foregroundColor: c.textPrimary,
            side: BorderSide(color: c.borderDefault),
            shape: const StadiumBorder(),
            padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s5, vertical: VelaSpace.s3),
          );
    final child = busy
        ? const SizedBox.square(dimension: 16, child: CircularProgressIndicator(strokeWidth: 2))
        : Text(label, style: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w600));
    return primary ? FilledButton(onPressed: busy ? null : onPressed, style: style, child: child) : OutlinedButton(onPressed: onPressed, style: style, child: child);
  }
}

/// „Új lejátszási lista” (vagy átnevezés, ha [rename] meg van adva). Foglalt névnél a mező
/// alatt az „elnémuló hullám”. A kész listát adja vissza (átnevezésnél az új nevet).
Future<PlaylistSummary?> showPlaylistNameDialog(BuildContext context, {List<int> trackIds = const [], PlaylistSummary? rename}) =>
    showGlassDialog<PlaylistSummary>(context, _NameDialog(trackIds: trackIds, rename: rename));

class _NameDialog extends ConsumerStatefulWidget {
  const _NameDialog({required this.trackIds, this.rename});
  final List<int> trackIds;
  final PlaylistSummary? rename;

  @override
  ConsumerState<_NameDialog> createState() => _NameDialogState();
}

class _NameDialogState extends ConsumerState<_NameDialog> {
  late final _name = TextEditingController(text: widget.rename?.name ?? '');
  String? _error;
  bool _busy = false;

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  Future<void> _save() async {
    final name = _name.text.trim();
    if (name.isEmpty) {
      setState(() => _error = 'Adj nevet a listának.');
      return;
    }
    final old = widget.rename;
    if (old != null && name == old.name) {
      Navigator.of(context).pop();
      return;
    }
    setState(() {
      _busy = true;
      _error = null;
    });
    final actions = ref.read(playlistActionsProvider);
    try {
      final PlaylistSummary result;
      if (old != null) {
        await actions.rename(old.id, name);
        result = PlaylistSummary(id: old.id, name: name, trackCount: old.trackCount, durationMs: old.durationMs, covers: old.covers);
      } else {
        result = await actions.create(name, trackIds: widget.trackIds);
      }
      if (mounted) Navigator.of(context).pop(result);
    } catch (e) {
      if (!mounted) return;
      setState(() {
        _busy = false;
        _error = isNameTaken(e) ? 'Ilyen nevű lista már van.' : (e is ApiException ? e.message : '$e');
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final rename = widget.rename != null;
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text(rename ? 'Lista átnevezése' : 'Új lejátszási lista', style: VelaTypography.title.copyWith(color: c.textPrimary, fontSize: 22)),
        const SizedBox(height: VelaSpace.s2),
        Text(
          rename ? 'Az új név azonnal látszik mindenhol.' : 'A lista csak a tiéd; később átnevezheted.',
          style: VelaTypography.bodySm.copyWith(color: c.textSecondary),
        ),
        const SizedBox(height: VelaSpace.s5),
        VelaField(
          label: 'Név',
          controller: _name,
          autofocus: true,
          error: _error,
          onChanged: (_) {
            if (_error != null) setState(() => _error = null);
          },
          onSubmitted: (_) => _save(),
        ),
        const SizedBox(height: 22),
        Row(mainAxisAlignment: MainAxisAlignment.end, children: [
          DialogButton(label: 'Mégse', onPressed: () => Navigator.of(context).pop()),
          const SizedBox(width: 10),
          DialogButton(label: rename ? 'Mentés' : 'Létrehozás', primary: true, busy: _busy, onPressed: _save),
        ]),
      ],
    );
  }
}

/// Megerősítés (pl. lista törlése). `true`, ha jóváhagyták.
Future<bool> confirmDialog(BuildContext context, {required String title, required String text, required String action}) async {
  final ok = await showGlassDialog<bool>(
    context,
    Builder(builder: (context) {
      final c = context.vela;
      return Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Text(title, style: VelaTypography.title.copyWith(color: c.textPrimary, fontSize: 22)),
        const SizedBox(height: VelaSpace.s2),
        Text(text, style: VelaTypography.bodySm.copyWith(color: c.textSecondary)),
        const SizedBox(height: 22),
        Row(mainAxisAlignment: MainAxisAlignment.end, children: [
          DialogButton(label: 'Mégse', onPressed: () => Navigator.of(context).pop(false)),
          const SizedBox(width: 10),
          DialogButton(label: action, primary: true, danger: true, onPressed: () => Navigator.of(context).pop(true)),
        ]),
      ]);
    }),
  );
  return ok ?? false;
}
