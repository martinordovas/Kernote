/// Root widget: theme, navigation shell, and lifecycle forwarding.
library;

import 'package:material_ui/material_ui.dart';

import '../core/app_services.dart';
import '../core/models/enums.dart';
import 'shell.dart';
import 'theme.dart';

class KernoteApp extends StatefulWidget {
  const KernoteApp({super.key, required this.services});

  final AppServices services;

  @override
  State<KernoteApp> createState() => _KernoteAppState();
}

class _KernoteAppState extends State<KernoteApp> with WidgetsBindingObserver {
  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.resumed) {
      widget.services.sync.onAppResumed();
    } else {
      widget.services.sync.onAppPaused();
    }
  }

  ThemeMode _themeMode(ThemePreference preference) {
    switch (preference) {
      case ThemePreference.light:
        return ThemeMode.light;
      case ThemePreference.dark:
        return ThemeMode.dark;
      case ThemePreference.system:
        return ThemeMode.system;
    }
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: widget.services.theme,
      builder: (context, _) {
        final accent = widget.services.theme.accent;
        return MaterialApp(
          title: 'Kernote',
          debugShowCheckedModeBanner: false,
          theme: buildKernoteTheme(Brightness.light, accent),
          darkTheme: buildKernoteTheme(Brightness.dark, accent),
          themeMode: _themeMode(widget.services.theme.preference),
          home: AppShell(services: widget.services),
        );
      },
    );
  }
}
