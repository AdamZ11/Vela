import 'package:material_ui/material_ui.dart';
import 'package:vela_ui/vela_ui.dart';

import 'now_playing/now_playing_page.dart';

class VelaApp extends StatelessWidget {
  const VelaApp({super.key});

  @override
  Widget build(BuildContext context) => MaterialApp(
        title: 'Vela',
        debugShowCheckedModeBanner: false,
        theme: VelaTheme.dark(),
        home: const NowPlayingPage(),
      );
}
