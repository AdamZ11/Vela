import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_ui/vela_ui.dart';

import '../library/widgets.dart' show InCollection;
import 'nav.dart';

/// A Gyűjteményem fülei, a sorrend az ötletoldal szerint. A Videók az oldalsáv tetején külön
/// menüpont (nagy kiemelt koncerttel), ezért nem fül.
const _tabs = <(String, Dest)>[
  ('Listák', PlaylistsDest()),
  ('Albumok', AlbumsDest()),
  ('Számok', TracksDest()),
  ('Előadók', ArtistsDest()),
  ('Mappák', FoldersDest()),
];

/// A gyűjtemény egyik nézete-e (a fülsor ezek fölött látszik); egy előadó albumai vagy egy
/// almappa már nem.
bool isCollection(Dest d) => switch (d) {
      PlaylistsDest() || TracksDest() || ArtistsDest() => true,
      AlbumsDest(:final artistId) => artistId == null,
      FoldersDest(:final path) => path == null,
      _ => false,
    };

/// Gyűjteményem: cím, alatta a fülek (Listák, Albumok, Számok, Előadók, Mappák), és a
/// kiválasztott nézet.
class CollectionFrame extends ConsumerWidget {
  const CollectionFrame({super.key, required this.current, required this.child});
  final Dest current;
  final Widget child;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final nav = ref.read(navProvider.notifier);
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Text('Gyűjteményem', style: VelaTypography.h2.copyWith(color: c.textPrimary)),
      const SizedBox(height: VelaSpace.s3),
      DecoratedBox(
        decoration: BoxDecoration(border: Border(bottom: BorderSide(color: c.borderSubtle))),
        child: Row(children: [
          for (final (label, dest) in _tabs) _Tab(label: label, selected: dest == current, onTap: () => nav.go(dest)),
        ]),
      ),
      const SizedBox(height: VelaSpace.s6),
      Expanded(child: InCollection(child: child)),
    ]);
  }
}

class _Tab extends StatefulWidget {
  const _Tab({required this.label, required this.selected, required this.onTap});
  final String label;
  final bool selected;
  final VoidCallback onTap;

  @override
  State<_Tab> createState() => _TabState();
}

class _TabState extends State<_Tab> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    final on = widget.selected;
    return Semantics(
      button: true,
      selected: on,
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        onEnter: (_) => setState(() => _hover = true),
        onExit: (_) => setState(() => _hover = false),
        child: GestureDetector(
          onTap: widget.onTap,
          child: Container(
            padding: const EdgeInsets.fromLTRB(VelaSpace.s1, VelaSpace.s2, VelaSpace.s1, VelaSpace.s2),
            margin: const EdgeInsets.only(right: VelaSpace.s6),
            decoration: BoxDecoration(border: Border(bottom: BorderSide(color: on ? c.brandAmber : Colors.transparent, width: 2))),
            child: Text(
              widget.label,
              style: VelaTypography.body.copyWith(
                fontWeight: on ? FontWeight.w600 : FontWeight.w500,
                color: on || _hover ? c.textPrimary : c.textSecondary,
              ),
            ),
          ),
        ),
      ),
    );
  }
}
