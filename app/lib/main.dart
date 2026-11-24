import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'core/engine_controller.dart';
import 'features/nearby/nearby_screen.dart';
import 'features/peers/trusted_devices_screen.dart';
import 'features/settings/settings_diagnostics_screen.dart';
import 'features/transfers/partial_transfers_screen.dart';
import 'features/transfers/transfer_progress_card.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  runApp(
    const ProviderScope(
      child: SecureShareApp(),
    ),
  );
}

class SecureShareApp extends ConsumerStatefulWidget {
  const SecureShareApp({super.key});

  @override
  ConsumerState<SecureShareApp> createState() => _SecureShareAppState();
}

class _SecureShareAppState extends ConsumerState<SecureShareApp> {
  @override
  void initState() {
    super.initState();
    // Initialize the hot-restart-safe engine singleton (§9.1, §9.3)
    WidgetsBinding.instance.addPostFrameCallback((_) {
      ref.read(engineServiceProvider).initWithDefaults();
    });
  }

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'SecureShare',
      debugShowCheckedModeBanner: false,
      theme: ThemeData(
        useMaterial3: true,
        colorScheme: ColorScheme.fromSeed(
          seedColor: const Color(0xFF1E88E5),
          brightness: Brightness.light,
        ),
      ),
      darkTheme: ThemeData(
        useMaterial3: true,
        colorScheme: ColorScheme.fromSeed(
          seedColor: const Color(0xFF1E88E5),
          brightness: Brightness.dark,
        ),
      ),
      home: const MainNavigationShell(),
    );
  }
}

class MainNavigationShell extends StatefulWidget {
  const MainNavigationShell({super.key});

  @override
  State<MainNavigationShell> createState() => _MainNavigationShellState();
}

class _MainNavigationShellState extends State<MainNavigationShell> {
  int _currentIndex = 0;

  final _screens = const [
    NearbyScreen(),
    PartialTransfersScreen(),
    TrustedDevicesScreen(),
    SettingsDiagnosticsScreen(),
  ];

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: Column(
        children: [
          Expanded(child: _screens[_currentIndex]),
          // Decoupled 10 Hz Progress Card pinned above navigation bar (§9.2)
          const TransferProgressCard(),
        ],
      ),
      bottomNavigationBar: NavigationBar(
        selectedIndex: _currentIndex,
        onDestinationSelected: (idx) => setState(() => _currentIndex = idx),
        destinations: const [
          NavigationDestination(
            icon: Icon(Icons.radar),
            selectedIcon: Icon(Icons.radar, color: Colors.blue),
            label: 'Nearby',
          ),
          NavigationDestination(
            icon: Icon(Icons.incomplete_circle),
            selectedIcon: Icon(Icons.incomplete_circle, color: Colors.blue),
            label: 'Partials',
          ),
          NavigationDestination(
            icon: Icon(Icons.verified_user_outlined),
            selectedIcon: Icon(Icons.verified_user, color: Colors.blue),
            label: 'Trusted',
          ),
          NavigationDestination(
            icon: Icon(Icons.settings_outlined),
            selectedIcon: Icon(Icons.settings, color: Colors.blue),
            label: 'Settings',
          ),
        ],
      ),
    );
  }
}

