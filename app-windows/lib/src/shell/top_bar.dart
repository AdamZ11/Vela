import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_api/vela_api.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../update/update_ui.dart';
import 'nav.dart';

/// A kereső mezője (a Ctrl+F és a Ctrl+K ide visz).
final searchFocusProvider = Provider<FocusNode>((ref) {
  final f = FocusNode(debugLabel: 'kereső');
  ref.onDispose(f.dispose);
  return f;
});

/// Ékezet- és kisbetű-független összevetéshez: „Lídia” → „lidia”.
String fold(String s) {
  const from = 'áéíóöőúüűÁÉÍÓÖŐÚÜŰàâäèêëîïôùûçñ';
  const to = 'aeiooouuuaeiooouuuaaaeeeiiouucn';
  final b = StringBuffer();
  for (final r in s.runes) {
    final ch = String.fromCharCode(r);
    final i = from.indexOf(ch);
    b.write(i >= 0 ? to[i] : ch.toLowerCase());
  }
  return b.toString();
}

/// A szöveg, a keresett rész kiemelve (borostyán).
class Highlighted extends StatelessWidget {
  const Highlighted(this.text, this.query, {super.key, required this.style, this.maxLines = 1});
  final String text;
  final String query;
  final TextStyle style;
  final int maxLines;

  @override
  Widget build(BuildContext context) {
    final q = fold(query.trim());
    final i = q.isEmpty ? -1 : fold(text).indexOf(q);
    if (i < 0) return Text(text, maxLines: maxLines, overflow: TextOverflow.ellipsis, style: style);
    return Text.rich(
      TextSpan(children: [
        TextSpan(text: text.substring(0, i)),
        TextSpan(text: text.substring(i, i + q.length), style: TextStyle(color: context.vela.brandAmber)),
        TextSpan(text: text.substring(i + q.length)),
      ]),
      maxLines: maxLines,
      overflow: TextOverflow.ellipsis,
      style: style,
    );
  }
}

/// Vissza/előre, kereső, fiók.
class ShellTopBar extends ConsumerWidget {
  const ShellTopBar({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final nav = ref.watch(navProvider);
    final ctl = ref.read(navProvider.notifier);
    return Row(
      children: [
        _RoundButton(icon: VelaIcons.chevronLeft, label: 'Vissza', onPressed: nav.canBack ? ctl.back : null),
        const SizedBox(width: VelaSpace.s2),
        _RoundButton(icon: VelaIcons.chevronRight, label: 'Előre', onPressed: nav.canForward ? ctl.forward : null),
        const SizedBox(width: VelaSpace.s4),
        // Egy Expanded (nem Flexible + Spacer, amelyek megfeleznék a helyet): a fiók gombja széles
        // (kinagyított) ablakban is a jobb szélen marad.
        Expanded(child: Align(alignment: Alignment.centerLeft, child: ConstrainedBox(constraints: const BoxConstraints(maxWidth: 520), child: const SearchBox()))),
        const SizedBox(width: VelaSpace.s4),
        // Csak akkor látszik, ha van újabb Vela.
        const UpdatePill(),
        const _AccountMenu(),
      ],
    );
  }
}

class _RoundButton extends StatelessWidget {
  const _RoundButton({required this.icon, required this.label, this.onPressed});
  final VelaIcons icon;
  final String label;
  final VoidCallback? onPressed;

  @override
  Widget build(BuildContext context) => VelaIconButton(icon: icon, label: label, size: 36, iconSize: 18, background: const Color(0x4D000000), onPressed: onPressed);
}

/// A felső kereső: gépelés közben lenyíló találatok (előadó, dalok, albumok), Enterre a
/// teljes találati oldal.
class SearchBox extends ConsumerStatefulWidget {
  const SearchBox({super.key});

  @override
  ConsumerState<SearchBox> createState() => _SearchBoxState();
}

/// Egy választható sor a lenyíló listában.
typedef _Hit = ({String key, VoidCallback run});

class _SearchBoxState extends ConsumerState<SearchBox> {
  final _text = TextEditingController();
  final _portal = OverlayPortalController();
  final _link = LayerLink();
  Timer? _debounce;
  String _query = '';
  int _highlight = -1;
  List<_Hit> _hits = const [];

  /// A közös fókusz (Ctrl+F), eltéve, mert a dispose-ban a ref már nem használható.
  late final FocusNode _focus = ref.read(searchFocusProvider);

  @override
  void initState() {
    super.initState();
    _focus.addListener(_focusChanged);
    final current = ref.read(navProvider).current;
    if (current is SearchDest) _text.text = current.query;
  }

  @override
  void dispose() {
    _focus.removeListener(_focusChanged);
    _debounce?.cancel();
    _text.dispose();
    super.dispose();
  }

  void _focusChanged() {
    if (!_focus.hasFocus) {
      // Kattintás a listában: előbb fusson le a választás.
      Future<void>.delayed(const Duration(milliseconds: 150), () {
        if (mounted && !_focus.hasFocus) _portal.hide();
      });
    } else if (_query.isNotEmpty && !_onSearchPage) {
      _portal.show();
    }
  }

  /// A teljes találati oldalon a lenyíló lista fölösleges: az oldal maga frissül.
  bool get _onSearchPage => ref.read(navProvider).current is SearchDest;

  void _changed(String v) {
    _debounce?.cancel();
    _debounce = Timer(const Duration(milliseconds: 200), () {
      if (!mounted) return;
      setState(() {
        _query = v.trim();
        _highlight = -1;
      });
      if (_query.isEmpty || _onSearchPage) {
        _portal.hide();
      } else {
        _portal.show();
      }
      if (_onSearchPage) ref.read(navProvider.notifier).replace(SearchDest(_query));
    });
  }

  void _close() {
    _portal.hide();
    _focus.unfocus();
  }

  void _submit() {
    if (_highlight >= 0 && _highlight < _hits.length) {
      _hits[_highlight].run();
      return;
    }
    final q = _text.text.trim();
    _close();
    ref.read(nowPlayingOpenProvider.notifier).close();
    ref.read(navProvider.notifier).go(SearchDest(q));
  }

  KeyEventResult _key(FocusNode _, KeyEvent e) {
    if (e is! KeyDownEvent && e is! KeyRepeatEvent) return KeyEventResult.ignored;
    if (e.logicalKey == LogicalKeyboardKey.arrowDown && _hits.isNotEmpty) {
      setState(() => _highlight = (_highlight + 1) % _hits.length);
      return KeyEventResult.handled;
    }
    if (e.logicalKey == LogicalKeyboardKey.arrowUp && _hits.isNotEmpty) {
      setState(() => _highlight = _highlight <= 0 ? _hits.length - 1 : _highlight - 1);
      return KeyEventResult.handled;
    }
    if (e.logicalKey == LogicalKeyboardKey.escape) {
      if (_text.text.isNotEmpty && !_portal.isShowing) {
        _text.clear();
        _changed('');
      }
      _close();
      return KeyEventResult.handled;
    }
    return KeyEventResult.ignored;
  }

  @override
  Widget build(BuildContext context) {
    final c = context.vela;
    // A teljes oldalon a mező a keresőszót mutatja (vissza/előre lépéskor is).
    ref.listen(navProvider.select((n) => n.current), (_, next) {
      // Másik oldalra lépve a lenyíló lista bezárul.
      _portal.hide();
      if (next is SearchDest && next.query != _text.text.trim() && !_focus.hasFocus) {
        _text.text = next.query;
        _query = next.query;
      }
    });
    return CompositedTransformTarget(
      link: _link,
      child: OverlayPortal(
        controller: _portal,
        overlayChildBuilder: (context) => CompositedTransformFollower(
          link: _link,
          targetAnchor: Alignment.bottomLeft,
          offset: const Offset(0, 6),
          child: Align(
            alignment: Alignment.topLeft,
            child: TapRegion(
              groupId: _link,
              child: _Dropdown(
                query: _query,
                highlight: _highlight,
                onHits: (hits) => _hits = hits,
                onDone: _close,
                onFullPage: _submit,
              ),
            ),
          ),
        ),
        child: TapRegion(
          groupId: _link,
          onTapOutside: (_) => _portal.hide(),
          child: Focus(
            onKeyEvent: _key,
            skipTraversal: true,
            child: TextField(
              controller: _text,
              focusNode: _focus,
              onChanged: _changed,
              onSubmitted: (_) => _submit(),
              style: VelaTypography.body.copyWith(color: c.textPrimary),
              cursorColor: c.actionAccent,
              decoration: InputDecoration(
                isDense: true,
                hintText: 'Előadó, album vagy dal',
                hintStyle: VelaTypography.body.copyWith(color: c.textMuted),
                filled: true,
                fillColor: const Color(0x59000000),
                contentPadding: const EdgeInsets.symmetric(vertical: 11),
                prefixIcon: Padding(padding: const EdgeInsets.symmetric(horizontal: 12), child: VelaSvgIcon(VelaIcons.search, size: 17, color: c.textSecondary)),
                prefixIconConstraints: const BoxConstraints(minWidth: 40),
                suffixIcon: _text.text.isEmpty
                    ? null
                    : IconButton(
                        tooltip: 'Törlés',
                        onPressed: () {
                          _text.clear();
                          _changed('');
                          _focus.requestFocus();
                        },
                        icon: VelaSvgIcon(VelaIcons.close, size: 14, color: c.textSecondary),
                      ),
                enabledBorder: OutlineInputBorder(borderRadius: BorderRadius.circular(VelaRadius.pill), borderSide: BorderSide(color: c.borderSubtle)),
                focusedBorder: OutlineInputBorder(
                  borderRadius: BorderRadius.circular(VelaRadius.pill),
                  borderSide: BorderSide(color: c.actionAccent.withValues(alpha: 0.8), width: 1.4),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _Dropdown extends ConsumerStatefulWidget {
  const _Dropdown({required this.query, required this.highlight, required this.onHits, required this.onDone, required this.onFullPage});
  final String query;
  final int highlight;
  final ValueChanged<List<_Hit>> onHits;
  final VoidCallback onDone;
  final VoidCallback onFullPage;

  @override
  ConsumerState<_Dropdown> createState() => _DropdownState();
}

class _DropdownState extends ConsumerState<_Dropdown> {
  /// Az előző keresőszó találatai: amíg az új töltődik, ezek maradnak (a lista nem ugrik vissza
  /// „Keresés…”-re minden leütésnél), felül vékony töltéscsíkkal.
  SearchResult? _last;

  @override
  Widget build(BuildContext context) {
    final query = widget.query;
    final highlight = widget.highlight;
    final onHits = widget.onHits;
    final onDone = widget.onDone;
    final onFullPage = widget.onFullPage;
    final c = context.vela;
    final result = ref.watch(searchProvider(query));
    if (result.value case final v?) _last = v;
    final r = result.value ?? _last;
    final refreshing = result.isLoading && result.value == null && r != null;
    final nav = ref.read(navProvider.notifier);
    final np = ref.read(nowPlayingOpenProvider.notifier);
    final player = ref.read(playerProvider.notifier);
    final hits = <_Hit>[];
    final rows = <Widget>[];

    void section(String title) => rows.add(Padding(
          padding: const EdgeInsets.fromLTRB(VelaSpace.s4, VelaSpace.s3, VelaSpace.s4, VelaSpace.s1),
          child: Text(title.toUpperCase(), style: VelaTypography.labelCaps.copyWith(color: c.textMuted)),
        ));
    void hit(String key, Widget Function(bool selected) build, VoidCallback run) {
      final i = hits.length;
      void go() {
        onDone();
        run();
      }

      hits.add((key: key, run: go));
      rows.add(_HitRow(selected: i == highlight, onTap: go, child: build(i == highlight)));
    }

    if (r != null) {
      final artists = r.artists.take(2).toList();
      final tracks = r.tracks.take(4).toList();
      final albums = r.albums.take(3).toList();
      if (artists.isNotEmpty) section('Előadó');
      for (final a in artists) {
        hit('a${a.id}', (_) => _HitContent(
              cover: ref.watch(coverImageProvider((a.cover, 128))),
              round: true,
              title: Highlighted(a.name, query, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
              subtitle: 'Előadó · ${a.albumCount} album',
            ), () {
          np.close();
          nav.go(AlbumsDest(artistId: a.id, artistName: a.name));
        });
      }
      if (tracks.isNotEmpty) section('Dalok');
      for (final t in tracks) {
        hit('t${t.id}', (_) => _HitContent(
              cover: ref.watch(coverImageProvider((t.cover, 128))),
              title: Highlighted(t.title, query, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
              subtitle: '${t.shownArtist} · ${t.albumTitle}',
              tag: FormatTag(t.resolution, tone: toneOfServer(t.quality)),
            ), () => player.playTracks([t], from: PlayingFrom(query, 'keresés')));
      }
      if (albums.isNotEmpty) section('Albumok');
      for (final a in albums) {
        hit('l${a.id}', (_) => _HitContent(
              cover: ref.watch(coverImageProvider((a.cover, 128))),
              title: Highlighted(a.title, query, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
              subtitle: [a.releaseType.label, a.artist.name, if (a.year != null) '${a.year}'].join(' · '),
              tag: FormatTag(a.resolution, tone: toneOfServer(a.quality)),
            ), () {
          np.close();
          nav.go(AlbumDest(a.id));
        });
      }
    }
    onHits(hits);

    return Material(
      color: Colors.transparent,
      child: Container(
        width: 460,
        constraints: const BoxConstraints(maxHeight: 520),
        decoration: BoxDecoration(
          color: const Color(0xF50E0E12),
          borderRadius: BorderRadius.circular(VelaRadius.card),
          border: Border.all(color: c.borderDefault),
          boxShadow: VelaElevation.floating,
        ),
        child: AnimatedSize(
          duration: const Duration(milliseconds: 160),
          curve: Curves.easeOut,
          alignment: Alignment.topCenter,
          child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            SizedBox(
              height: 2,
              child: AnimatedOpacity(
                opacity: refreshing ? 1 : 0,
                duration: const Duration(milliseconds: 150),
                child: LinearProgressIndicator(minHeight: 2, backgroundColor: Colors.transparent, color: c.actionAccent.withValues(alpha: 0.7)),
              ),
            ),
            if (result.isLoading && r == null)
              Padding(padding: const EdgeInsets.all(VelaSpace.s5), child: Text('Keresés…', style: VelaTypography.bodySm.copyWith(color: c.textSecondary)))
            else if (result.hasError)
              Padding(padding: const EdgeInsets.all(VelaSpace.s5), child: Text('A keresés nem sikerült: ${result.error}', style: VelaTypography.bodySm.copyWith(color: c.textSecondary)))
            else if (r != null && r.isEmpty)
              Padding(padding: const EdgeInsets.all(VelaSpace.s5), child: Text('Nincs találat erre: „$query”.', style: VelaTypography.bodySm.copyWith(color: c.textSecondary)))
            else
              Flexible(child: ListView(shrinkWrap: true, padding: const EdgeInsets.only(bottom: VelaSpace.s2), children: rows)),
            if (r != null && !r.isEmpty) ...[
              Divider(height: 1, color: c.borderSubtle),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s4, vertical: 10),
                child: Row(children: [
                  Text('Összes találat: ${r.count}', style: VelaTypography.meta.copyWith(color: c.textSecondary)),
                  const Spacer(),
                  GestureDetector(
                    onTap: onFullPage,
                    child: Text.rich(
                      TextSpan(children: [
                        WidgetSpan(alignment: PlaceholderAlignment.middle, child: _Kbd('Enter')),
                        const TextSpan(text: ' teljes oldal  ·  '),
                        WidgetSpan(alignment: PlaceholderAlignment.middle, child: _Kbd('↑↓')),
                        const TextSpan(text: ' választás'),
                      ]),
                      style: VelaTypography.meta.copyWith(color: c.textSecondary),
                    ),
                  ),
                ]),
              ),
            ],
          ],
        ),
        ),
      ),
    );
  }
}

class _Kbd extends StatelessWidget {
  const _Kbd(this.text);
  final String text;

  @override
  Widget build(BuildContext context) => Container(
        padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
        decoration: BoxDecoration(borderRadius: BorderRadius.circular(4), border: Border.all(color: context.vela.borderDefault)),
        child: Text(text, style: VelaTypography.mono.copyWith(fontSize: 10, color: context.vela.textSecondary)),
      );
}

class _HitRow extends StatefulWidget {
  const _HitRow({required this.selected, required this.onTap, required this.child});
  final bool selected;
  final VoidCallback onTap;
  final Widget child;

  @override
  State<_HitRow> createState() => _HitRowState();
}

class _HitRowState extends State<_HitRow> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) => MouseRegion(
        cursor: SystemMouseCursors.click,
        onEnter: (_) => setState(() => _hover = true),
        onExit: (_) => setState(() => _hover = false),
        child: GestureDetector(
          onTap: widget.onTap,
          child: Container(
            margin: const EdgeInsets.symmetric(horizontal: VelaSpace.s2),
            padding: const EdgeInsets.symmetric(horizontal: VelaSpace.s2, vertical: 6),
            decoration: BoxDecoration(
              color: widget.selected || _hover ? const Color(0x1AFFFFFF) : Colors.transparent,
              borderRadius: BorderRadius.circular(VelaRadius.control),
            ),
            child: widget.child,
          ),
        ),
      );
}

class _HitContent extends StatelessWidget {
  const _HitContent({required this.cover, required this.title, required this.subtitle, this.tag, this.round = false});
  final ImageProvider? cover;
  final Widget title;
  final String subtitle;
  final Widget? tag;
  final bool round;

  @override
  Widget build(BuildContext context) => Row(children: [
        CoverBox(image: cover, size: 36, radius: round ? 18 : VelaRadius.coverSmall),
        const SizedBox(width: VelaSpace.s3),
        Expanded(
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            title,
            Text(subtitle, maxLines: 1, overflow: TextOverflow.ellipsis, style: VelaTypography.meta.copyWith(color: context.vela.textSecondary)),
          ]),
        ),
        if (tag != null) ...[const SizedBox(width: VelaSpace.s2), tag!],
      ]);
}

/// A felhasználó kezdőbetűi körben; menü: Beállítások, Kijelentkezés.
class _AccountMenu extends ConsumerWidget {
  const _AccountMenu();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final s = ref.watch(sessionProvider).value;
    if (s is! LoggedIn) return const SizedBox();
    final name = s.user.shownName;
    final initials = name.split(RegExp(r'\s+')).where((p) => p.isNotEmpty).take(2).map((p) => p[0].toUpperCase()).join();
    return MenuAnchor(
      alignmentOffset: const Offset(-160, 8),
      style: MenuStyle(
        backgroundColor: WidgetStatePropertyAll(c.backgroundPopover),
        shape: WidgetStatePropertyAll(RoundedRectangleBorder(borderRadius: BorderRadius.circular(VelaRadius.card), side: BorderSide(color: c.borderDefault))),
      ),
      menuChildren: [
        Padding(
          padding: const EdgeInsets.fromLTRB(VelaSpace.s4, VelaSpace.s3, VelaSpace.s4, VelaSpace.s2),
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(name, style: VelaTypography.body.copyWith(fontWeight: FontWeight.w600, color: c.textPrimary)),
            Text('${s.user.role == Role.admin ? 'Adminisztrátor' : 'Hallgató'} · ${s.serverName}', style: VelaTypography.meta.copyWith(color: c.textSecondary)),
          ]),
        ),
        const Divider(),
        MenuItemButton(
          leadingIcon: VelaSvgIcon(VelaIcons.settings, size: 16, color: c.textSecondary),
          onPressed: () {
            ref.read(nowPlayingOpenProvider.notifier).close();
            ref.read(navProvider.notifier).go(const SettingsDest());
          },
          child: const Text('Beállítások'),
        ),
        MenuItemButton(
          leadingIcon: VelaSvgIcon(VelaIcons.logout, size: 16, color: c.textSecondary),
          onPressed: () => ref.read(sessionProvider.notifier).logout(),
          child: const Text('Kijelentkezés'),
        ),
      ],
      builder: (context, controller, _) => Tooltip(
        message: name,
        child: InkWell(
          customBorder: const CircleBorder(),
          onTap: () => controller.isOpen ? controller.close() : controller.open(),
          child: Container(
            width: 38,
            height: 38,
            alignment: Alignment.center,
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              gradient: LinearGradient(begin: Alignment.topLeft, end: Alignment.bottomRight, colors: [c.brandViolet, c.brandPink]),
            ),
            child: Text(initials, style: VelaTypography.bodySm.copyWith(fontWeight: FontWeight.w700, color: Colors.white)),
          ),
        ),
      ),
    );
  }
}
