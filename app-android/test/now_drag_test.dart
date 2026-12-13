import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vela_mobile/src/now/now_playing.dart';

/// A Most szól útvonala egyszerű tartalommal (a húzás viselkedéséhez nem kell a lejátszó).
class _Route extends NowPlayingRoute {
  @override
  Widget buildPage(BuildContext context, Animation<double> animation, Animation<double> secondaryAnimation) =>
      const Material(child: NowPlayingDragArea(opening: false, child: SizedBox.expand(child: Text('Most szól'))));
}

void main() {
  testWidgets('a záró húzás nem zár be egy közben fölé nyílt képernyőt', (tester) async {
    final key = GlobalKey<NavigatorState>();
    await tester.pumpWidget(MaterialApp(navigatorKey: key, home: const Scaffold(body: Text('Kezdőlap'))));
    key.currentState!.push(_Route());
    await tester.pumpAndSettle();

    // Húzás lefelé (zárásra elég messzire), és közben egy másik képernyő nyílik fölé.
    final gesture = await tester.startGesture(tester.getCenter(find.text('Most szól')));
    await gesture.moveBy(const Offset(0, 40));
    await gesture.moveBy(const Offset(0, 300));
    await tester.pump();
    key.currentState!.push(MaterialPageRoute<void>(builder: (_) => const Scaffold(body: Text('Lidia Mare albuma'))));
    await tester.pump();
    await gesture.up();
    await tester.pumpAndSettle();

    expect(find.text('Lidia Mare albuma'), findsOneWidget, reason: 'a fölé nyílt képernyő marad');
    key.currentState!.pop();
    await tester.pumpAndSettle();
    expect(find.text('Most szól'), findsOneWidget, reason: 'a Most szól visszaállt, nem zárult be');
  });
}
