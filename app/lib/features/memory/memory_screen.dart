import 'package:flutter/widgets.dart';

import '../../core/model.dart';
import 'memory_page.dart';

/// What Orion remembers about one computer: the notes, the switch, and forgetting everything.
class MemoryScreen extends StatelessWidget {
  const MemoryScreen({super.key, required this.device});
  final Device device;

  @override
  Widget build(BuildContext context) => MemoryPage(device);
}
