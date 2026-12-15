/// Felfedezés: napi mixek, hangulat szerinti mix, „Mert sokat hallgattad…” és a ritkán
/// hallgatott kincsek (a szerver zeneelemzése alapján).
library;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_core/vela_core.dart';
import 'package:vela_ui/vela_ui.dart';

import '../home/home_page.dart' show DiscoverMixes, DiscoverPicks;
import '../widgets.dart';

class DiscoverPage extends ConsumerWidget {
  const DiscoverPage({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = context.vela;
    final d = ref.watch(discoverProvider);
    return Scaffold(
      backgroundColor: Colors.transparent,
      body: PageGlow(
        color: const Color(0xFF6D4BB8),
        child: SafeArea(
          bottom: false,
          child: RefreshIndicator(
            onRefresh: () => ref.refresh(discoverProvider.future),
            child: CustomScrollView(slivers: [
              SliverToBoxAdapter(
                child: Padding(
                  padding: const EdgeInsets.fromLTRB(pageMargin, 14, pageMargin, 0),
                  child: Text('Felfedezés', style: VelaTypography.h1.copyWith(fontSize: 30, color: c.textPrimary)),
                ),
              ),
              ...switch (d) {
                AsyncValue(:final value?) when value.analyzed == 0 => const [
                    SliverToBoxAdapter(
                      child: EmptyNote(
                        title: 'Még nincs javaslat',
                        text: 'A javaslatok a zeneelemzésből készülnek. Amint a szerver elemzett néhány dalt, itt megjelennek a napi mixek és a hangulat szerinti válogatás.',
                      ),
                    ),
                  ],
                AsyncValue(hasValue: true) => const [SliverToBoxAdapter(child: DiscoverMixes(moods: true)), SliverToBoxAdapter(child: DiscoverPicks())],
                AsyncError(:final error) => [
                    SliverFillRemaining(hasScrollBody: false, child: LoadError(error: error, onRetry: () => ref.invalidate(discoverProvider))),
                  ],
                _ => [const SliverToBoxAdapter(child: Padding(padding: EdgeInsets.only(top: 80), child: Loading()))],
              },
              const SliverToBoxAdapter(child: BottomGap()),
            ]),
          ),
        ),
      ),
    );
  }
}
