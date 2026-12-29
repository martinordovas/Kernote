/// Regression tests for the rule editor: switching the trigger to Schedule
/// must keep the action dropdown on a valid option (create/notify), and the
/// editor must save a valid schedule rule end to end.
library;

import 'package:flutter_test/flutter_test.dart';
import 'package:kernote_mobile/core/app_services.dart';
import 'package:kernote_mobile/core/models/rule.dart';
import 'package:kernote_mobile/ui/rules/rule_editor.dart';
import 'package:kernote_mobile/ui/services_scope.dart';
import 'package:material_ui/material_ui.dart';

Future<AppServices> _readyServices() async {
  final services = AppServices.forTest();
  await services.store.init();
  return services;
}

Widget _wrap(AppServices services) => MaterialApp(
      home: ServicesScope(
        services: services,
        child: const Scaffold(body: RuleEditorSheet()),
      ),
    );

void main() {
  testWidgets('switching trigger to schedule keeps the action dropdown valid',
      (tester) async {
    final services = await _readyServices();
    final i18n = AppServices.i18n;
    await tester.pumpWidget(_wrap(services));
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);

    // New rule defaults: trigger = completed, action = pin. Opening the
    // trigger dropdown and picking Schedule used to leave the action
    // dropdown with the invalid "pin" value (DropdownButton assertion).
    final triggerField = find
        .byWidgetPredicate((widget) => widget is DropdownButtonFormField)
        .first;
    await tester.tap(triggerField);
    await tester.pumpAndSettle();
    await tester.tap(find.text(i18n.t('ruleEditor.trigger.schedule')).last);
    await tester.pumpAndSettle();

    expect(tester.takeException(), isNull,
        reason: 'action dropdown must stay on a valid option');
    expect(find.text(i18n.t('ruleEditor.action.create')), findsWidgets);
    expect(
        find.text(i18n.t('ruleEditor.scheduleConditionHint')), findsOneWidget);

    await tester.pumpWidget(const SizedBox());
    await services.dispose();
  });

  testWidgets('schedule rule saves without exception', (tester) async {
    final services = await _readyServices();
    final i18n = AppServices.i18n;
    await tester.pumpWidget(_wrap(services));
    await tester.pumpAndSettle();

    await tester.enterText(find.byType(TextField).first, 'Weekly review');
    await tester.tap(find
        .byWidgetPredicate((widget) => widget is DropdownButtonFormField)
        .first);
    await tester.pumpAndSettle();
    await tester.tap(find.text(i18n.t('ruleEditor.trigger.schedule')).last);
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);

    // Schedule + create action: the create title is required.
    final createTitle = find.ancestor(
      of: find.text(i18n.t('ruleEditor.createTitleLabel')),
      matching: find.byType(TextField),
    );
    await tester.scrollUntilVisible(createTitle, 300,
        scrollable: find.byType(Scrollable).first);
    await tester.enterText(createTitle, 'Generated review note');
    await tester.pumpAndSettle();

    await tester.scrollUntilVisible(
        find.text(i18n.t('ruleEditor.submitNew')), 300,
        scrollable: find.byType(Scrollable).first);
    await tester.tap(find.text(i18n.t('ruleEditor.submitNew')));
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);

    expect(services.store.rules, hasLength(1));
    expect(services.store.rules.first.config.trigger, isA<ScheduleTrigger>());

    await tester.pumpWidget(const SizedBox());
    await services.dispose();
  });
}
