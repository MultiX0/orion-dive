import 'dart:math';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

import '../words/words.dart';
import 'bar.dart';
import 'measure.dart';
import 'page.dart';
import 'press.dart';
import 'room.dart';
import 'signs.dart';
import 'tokens.dart';
import 'waves.dart';

/// A page of the phone: the way back, and a large title that goes into the bar when the page is scrolled. Surfaces begin at 12 from the edge,
/// and the light comes from the upper corner.
class PhoneFrame extends StatefulWidget {
  const PhoneFrame({
    super.key,
    required this.title,
    this.note = '',
    this.child,
    this.slivers,
    this.body,
    this.onBack,
    this.end,
    this.foot,
    this.controller,
    this.tide = const Tide(strength: 0),
  }) : assert((child == null ? 0 : 1) + (slivers == null ? 0 : 1) + (body == null ? 0 : 1) == 1);
  final String title;

  /// A few words under the title.
  final String note;

  /// What the page is about, as tall as it needs. `slivers` is for long lists.
  final Widget? child;
  final List<Widget>? slivers;

  /// It fills the page under the title and is not scrolled.
  final Widget? body;
  final VoidCallback? onBack;

  /// A sign at the other end of the bar.
  final Widget? end;

  /// Stays at the lower edge, over the keyboard.
  final Widget? foot;
  final ScrollController? controller;
  final Tide tide;

  /// The bar with the way back.
  static const bar = 56.0;

  @override
  State<PhoneFrame> createState() => _PhoneFrameState();
}

class _PhoneFrameState extends State<PhoneFrame> {
  final _own = ScrollController();
  ScrollController get _scroll => widget.controller ?? _own;

  @override
  void dispose() {
    _own.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final k = Room.of(context).k, w = Words.of(context), safe = MediaQuery.viewPaddingOf(context), keyboard = MediaQuery.viewInsetsOf(context).bottom;
    final back = widget.onBack ?? (Navigator.of(context).canPop() ? () => Navigator.of(context).maybePop() : null);
    // Over the page the bar begins to be opaque here, so nothing is cut off at its lower edge.
    const under = 16.0;
    final foot = widget.foot, low = keyboard > 0 ? 10 * k : barLow(safe, k), end = foot == null ? (keyboard > 0 ? 0 : safe.bottom) + 24 * k : low + 78 * k;
    final title = _Large(widget.title, note: widget.note, k: k, top: (PhoneFrame.bar - 3) * k);
    final Widget page;
    if (widget.body != null) {
      page = Padding(
        padding: EdgeInsets.only(bottom: foot == null ? 0 : low + 78 * k),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            title,
            SizedBox(height: 17 * k),
            Expanded(child: widget.body!),
          ],
        ),
      );
    } else {
      page = Padding(
        padding: EdgeInsets.only(top: (PhoneFrame.bar - under) * k),
        child: Fades(
          controller: _scroll,
          top: under * k,
          bottom: foot == null ? 0 : 32 * k,
          gone: low + 40 * k,
          child: CustomScrollView(
            controller: _scroll,
            slivers: [
              SliverToBoxAdapter(
                child: _Large(widget.title, note: widget.note, k: k, top: (under - 3) * k),
              ),
              SliverPadding(
                padding: EdgeInsets.only(left: safe.left + 12 * k, right: safe.right + 12 * k, top: 17 * k, bottom: end),
                sliver: widget.slivers == null ? SliverToBoxAdapter(child: widget.child) : SliverMainAxisGroup(slivers: widget.slivers!),
              ),
            ],
          ),
        ),
      );
    }
    return TideHere(
      widget.tide,
      child: Padding(
        padding: EdgeInsets.only(top: safe.top, bottom: keyboard),
        child: Stack(
          children: [
            Positioned.fill(child: page),
            Positioned(
              left: safe.left,
              right: safe.right,
              height: PhoneFrame.bar * k,
              child: _Bar(widget.title, k: k, back: back, label: w.back, end: widget.end, scroll: widget.body == null ? _scroll : null),
            ),
            if (foot != null) Positioned(left: safe.left + 12 * k, right: safe.right + 12 * k, bottom: low, child: foot),
          ],
        ),
      ),
    );
  }
}

/// The title as it stands on a page that has not been scrolled.
class _Large extends StatelessWidget {
  const _Large(this.title, {required this.note, required this.k, required this.top});
  final String title, note;
  final double k, top;
  @override
  Widget build(BuildContext context) {
    final rtl = Directionality.of(context) == TextDirection.rtl;
    TextStyle style(double size) => type(size, title, weight: FontWeight.w600, height: 44 / 36);
    return Padding(
      // The first letter has air on its left, so that its stem and not its field stands over the other lines.
      padding: EdgeInsets.only(left: (rtl ? 20 : 19) * k, right: 20 * k, top: top),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Semantics(
            header: true,
            child: LayoutBuilder(
              builder: (context, box) => Named(title, style: style(sizeFor(title, box.maxWidth, 36 * k, 25 * k, style, MediaQuery.textScalerOf(context))), lines: 2),
            ),
          ),
          if (note.isNotEmpty)
            Padding(
              padding: EdgeInsets.only(left: rtl ? 0 : k, top: 2 * k),
              child: Text(
                bound(note),
                style: type(15 * k, note, color: Tone.second, height: 20 / 15),
              ),
            ),
        ],
      ),
    );
  }
}

class _Bar extends StatelessWidget {
  const _Bar(this.title, {required this.k, required this.back, required this.label, required this.end, required this.scroll});
  final String title, label;
  final double k;
  final VoidCallback? back;
  final Widget? end;
  final ScrollController? scroll;

  @override
  Widget build(BuildContext context) => Row(
    children: [
      if (back != null) BackSign(label: label, onTap: back, k: k) else SizedBox(width: 20 * k),
      Expanded(
        child: scroll == null
            ? const SizedBox()
            : ExcludeSemantics(
                child: AnimatedBuilder(
                  animation: scroll!,
                  builder: (context, child) {
                    final gone = scroll!.hasClients && scroll!.position.hasPixels ? scroll!.position.pixels : 0.0;
                    return Opacity(opacity: ((gone - 22 * k) / (16 * k)).clamp(0, 1).toDouble(), child: child);
                  },
                  child: Named(
                    title,
                    style: type(19 * k, title, weight: FontWeight.w600, height: 23 / 19).copyWith(letterSpacing: Words.arabic(title) ? 0 : -0.38 * k),
                  ),
                ),
              ),
      ),
      if (end != null)
        Padding(
          padding: EdgeInsetsDirectional.only(start: 8 * k, end: 6 * k),
          child: end,
        )
      else
        SizedBox(width: 20 * k),
    ],
  );
}

/// The way back, at the edge of the page.
class BackSign extends StatelessWidget {
  const BackSign({super.key, required this.label, required this.onTap, required this.k});
  final String label;
  final VoidCallback? onTap;
  final double k;
  @override
  Widget build(BuildContext context) => BarSign(Signs.caretLeftBold, label: label, onTap: onTap, size: 22, k: k);
}

/// A sign in the bar of a page.
class BarSign extends StatelessWidget {
  const BarSign(this.sign, {super.key, required this.label, required this.onTap, required this.k, this.size = 25, this.color = Tone.text});
  final IconData sign;
  final String label;
  final VoidCallback? onTap;
  final double k, size;
  final Color color;
  @override
  Widget build(BuildContext context) => Press(
    onTap: onTap,
    label: label,
    min: Size.square(max(44, 48 * k)),
    builder: (context, t) => DecoratedBox(
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(14 * k),
        border: Border.all(color: t.focus ? Tone.accent : const Color(0x00A8CCD8), width: 2),
      ),
      child: Padding(
        padding: EdgeInsets.all(5 * k),
        child: Icon(sign, size: size * k, color: t.hover ? Tone.accent : color),
      ),
    ),
  );
}

/// Lets what is scrolled out of sight go softly: at the top under a bar, at the lower edge behind one. Where nothing more follows, nothing is
/// taken away.
class Fades extends SingleChildRenderObjectWidget {
  const Fades({super.key, required this.controller, this.top = 0, this.bottom = 0, this.gone = 0, super.child});
  final ScrollController controller;

  /// How high the soft edges are. Under the lower one nothing is seen any more, as far up from the end as `gone` says.
  final double top, bottom, gone;
  @override
  RenderObject createRenderObject(BuildContext context) => _RenderFades(controller, top, bottom, gone);
  @override
  void updateRenderObject(BuildContext context, covariant RenderObject renderObject) {
    (renderObject as _RenderFades)
      ..controller = controller
      ..top = top
      ..bottom = bottom
      ..gone = gone;
  }
}

class _RenderFades extends RenderProxyBox {
  _RenderFades(this._controller, this._top, this._bottom, this._gone);
  ScrollController _controller;
  set controller(ScrollController v) {
    if (v == _controller) return;
    if (attached) {
      _controller.removeListener(markNeedsPaint);
      v.addListener(markNeedsPaint);
    }
    _controller = v;
    markNeedsPaint();
  }

  double _top, _bottom, _gone;
  set top(double v) {
    if (v == _top) return;
    _top = v;
    markNeedsPaint();
  }

  set bottom(double v) {
    if (v == _bottom) return;
    _bottom = v;
    markNeedsPaint();
  }

  set gone(double v) {
    if (v == _gone) return;
    _gone = v;
    markNeedsPaint();
  }

  @override
  void attach(PipelineOwner owner) {
    super.attach(owner);
    _controller.addListener(markNeedsPaint);
  }

  @override
  void detach() {
    _controller.removeListener(markNeedsPaint);
    super.detach();
  }

  @override
  bool get alwaysNeedsCompositing => child != null;

  @override
  void paint(PaintingContext context, Offset offset) {
    if (child == null) return;
    // Two pages can share the controller for a moment while one takes the place of the other.
    final at = _controller.positions.where((p) => p.hasPixels && p.hasContentDimensions).firstOrNull;
    double part(double over, double high) => high <= 0 ? 0 : (over / 16).clamp(0, 1).toDouble();
    final above = at == null ? 0.0 : part(at.extentBefore, _top), below = at == null ? 0.0 : part(at.extentAfter, _bottom);
    if (above == 0 && below == 0) {
      layer = null;
      return context.paintChild(child!, offset);
    }
    const full = Color(0xFF000000);
    final h = size.height, mask = (layer as ShaderMaskLayer?) ?? ShaderMaskLayer(), end = full.withValues(alpha: 1 - below);
    mask
      ..shader = ui.Gradient.linear(
        Offset.zero,
        Offset(0, h),
        [full.withValues(alpha: 1 - above), full, full, end, end],
        [0, (_top / h).clamp(0, 1), (1 - (_gone + _bottom) / h).clamp(0, 1), (1 - _gone / h).clamp(0, 1), 1],
      )
      ..maskRect = offset & size
      ..blendMode = BlendMode.dstIn;
    layer = mask;
    context.pushLayer(mask, super.paint, offset);
  }
}
