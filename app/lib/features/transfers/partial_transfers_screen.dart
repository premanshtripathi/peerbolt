import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import '../../core/engine_controller.dart';

/// Partial transfers management screen (§6.11, §10.2).
///
/// Displays incomplete `.part` downloads and their sidecar journals,
/// allowing one-tap deletion or resumption.
class PartialTransfersScreen extends ConsumerStatefulWidget {
  const PartialTransfersScreen({super.key});

  @override
  ConsumerState<PartialTransfersScreen> createState() => _PartialTransfersScreenState();
}

class _PartialTransfersScreenState extends ConsumerState<PartialTransfersScreen> {
  final TextEditingController _dirController = TextEditingController(text: '/tmp');

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      ref.read(partialTransfersProvider.notifier).loadForDir(_dirController.text.trim());
    });
  }

  @override
  void dispose() {
    _dirController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final partials = ref.watch(partialTransfersProvider);

    return Scaffold(
      appBar: AppBar(
        title: const Text('Partial Downloads'),
        actions: [
          IconButton(
            icon: const Icon(Icons.refresh),
            tooltip: 'Reload',
            onPressed: () {
              ref.read(partialTransfersProvider.notifier).loadForDir(_dirController.text.trim());
            },
          ),
        ],
      ),
      body: Column(
        children: [
          // Directory bar
          Padding(
            padding: const EdgeInsets.all(12.0),
            child: Row(
              children: [
                Expanded(
                  child: TextField(
                    controller: _dirController,
                    decoration: const InputDecoration(
                      labelText: 'Download Folder',
                      isDense: true,
                      border: OutlineInputBorder(),
                    ),
                  ),
                ),
                const SizedBox(width: 8),
                ElevatedButton(
                  onPressed: () {
                    ref.read(partialTransfersProvider.notifier).loadForDir(_dirController.text.trim());
                  },
                  child: const Text('Scan'),
                ),
              ],
            ),
          ),

          // Partials list
          Expanded(
            child: partials.isEmpty
                ? const Center(
                    child: Text(
                      'No partial downloads found in this directory.',
                      style: TextStyle(color: Colors.grey),
                    ),
                  )
                : ListView.separated(
                    padding: const EdgeInsets.all(12),
                    itemCount: partials.length,
                    separatorBuilder: (_, __) => const Divider(height: 1),
                    itemBuilder: (ctx, idx) {
                      final item = partials[idx];
                      final mb = (item.bytesTotal / (1024 * 1024)).toStringAsFixed(1);
                      final progress = item.totalSegments > 0
                          ? item.completedSegments / item.totalSegments
                          : 0.0;

                      return ListTile(
                        leading: const CircleAvatar(
                          child: Icon(Icons.incomplete_circle),
                        ),
                        title: Text(item.fileName, style: const TextStyle(fontWeight: FontWeight.bold)),
                        subtitle: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Text(
                              'Segments: ${item.completedSegments} / ${item.totalSegments} · $mb MB',
                              style: const TextStyle(fontSize: 12),
                            ),
                            const SizedBox(height: 4),
                            LinearProgressIndicator(value: progress),
                          ],
                        ),
                        isThreeLine: true,
                        trailing: IconButton(
                          icon: const Icon(Icons.delete_outline, color: Colors.red),
                          tooltip: 'Delete partial file',
                          onPressed: () {
                            ref.read(partialTransfersProvider.notifier).deletePartial(item.partPath);
                          },
                        ),
                      );
                    },
                  ),
          ),
        ],
      ),
    );
  }
}

