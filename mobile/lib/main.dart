import 'package:material_ui/material_ui.dart';

import 'core/app_services.dart';
import 'ui/app.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  final services = await AppServices.create();
  await services.notifications.init();
  runApp(KernoteApp(services: services));
}
