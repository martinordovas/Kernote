/// Regression tests for the Settings page and the app shell: inherited
/// lookups (ServicesScope) must never run from `initState`, and every section
/// must build when scrolled into view.
library;

import 'package:flutter_test/flutter_test.dart';
import 'package:kernote_mobile/core/app_services.dart';
import 'package:kernote_mobile/ui/settings/settings_page.dart';
import 'package:kernote_mobile/ui/shell.dart';
import 'package:material_ui/material_ui.dart';

Future<AppServices> _readyServices() async {
  final services = AppServices.forTest();
  await services.store.init();
  return services;
}

Widget _wrap(AppServices services, Widget child) => MaterialApp(
      home: ServicesScope(services: services, child: child),
    );

void main() {
  testWidgets('settings page scrolls to the server section without throwing',
      (tester) async {
    final services = await _readyServices();
    await tester.pumpWidget(_wrap(services, const SettingsPage()));
    await tester.pumpAndSettle();

    expect(tester.takeException(), isNull);
    expect(find.text('Settings'), findsOneWidget);

    // The Server section lives at the bottom of the lazy list; building it is
    // what used to trigger the initState inherited-lookup assertion.
    await tester.scrollUntilVisible(find.text('http://test.local'), 200);
    await tester.pumpAndSettle();

    expect(tester.takeException(), isNull);
    expect(find.text('http://test.local'), findsOneWidget);

    await tester.pumpWidget(const SizedBox());
    await services.dispose();
  });

  testWidgets('app shell switches between all five tabs without throwing',
      (tester) async {
    final services = await _readyServices();
    await tester.pumpWidget(_wrap(services, AppShell(services: services)));
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);

    for (final tab in const ['Due', 'Labels', 'Rules', 'Settings', 'Notes']) {
      await tester.tap(find.descendant(
        of: find.byType(NavigationBar),
        matching: find.text(tab),
      ));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull, reason: 'tab $tab must render');
    }

    // Enter Settings again and scroll to the Server section for good measure.
    await tester.tap(find.descendant(
      of: find.byType(NavigationBar),
      matching: find.text('Settings'),
    ));
    await tester.pumpAndSettle();
    await tester.scrollUntilVisible(find.text('http://test.local'), 200);
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);

    await tester.pumpWidget(const SizedBox());
    await services.dispose();
  });
}
