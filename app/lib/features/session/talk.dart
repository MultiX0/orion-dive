import 'dart:math';

import 'package:flutter/foundation.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

/// The place of the conversation. It begins under the picture of the computer and goes up behind it.
///
/// One turn stands directly under the picture. There the conversation is at rest, its offset is 0, and everything before it can be scrolled back.
/// The picture may become higher or lower at any time: a conversation at rest goes with it, one that somebody has scrolled stays where it is.
class TalkPort extends MultiChildRenderObjectWidget {
  const TalkPort({
    super.key,
    required this.offset,
    required this.top,
    required this.low,
    required this.gap,
    required this.from,
    this.holds = false,
    this.onFit,
    super.children,
  });
  final ViewportOffset offset;

  /// Where the picture ends, from the upper edge of this place.
  final ValueListenable<double> top;

  /// What is covered at the lower edge, and the room between the picture and the first turn.
  final double low, gap;

  /// The child that stands under the picture. Null for the first one from which all others have room as well.
  final int? from;

  /// The user has scrolled, so nothing under his finger may move by itself.
  final bool holds;

  /// Tells which child it was, when nobody has said it.
  final ValueChanged<int>? onFit;

  @override
  RenderTalk createRenderObject(BuildContext context) => RenderTalk(offset: offset, top: top, low: low, gap: gap, from: from, holds: holds, onFit: onFit);

  @override
  void updateRenderObject(BuildContext context, RenderTalk renderObject) => renderObject
    ..offset = offset
    ..top = top
    ..low = low
    ..gap = gap
    ..from = from
    ..holds = holds
    ..onFit = onFit;
}

class _Place extends ContainerBoxParentData<RenderBox> {
  /// From the upper edge of the turn under the picture. Null before it was laid out.
  double? y;
}

class RenderTalk extends RenderBox
    with ContainerRenderObjectMixin<RenderBox, _Place>, RenderBoxContainerDefaultsMixin<RenderBox, _Place>
    implements RenderAbstractViewport {
  RenderTalk({required this._offset, required this._top, required this._low, required this._gap, required this._from, required this._holds, this.onFit});

  ValueChanged<int>? onFit;

  ViewportOffset get offset => _offset;
  ViewportOffset _offset;
  set offset(ViewportOffset to) {
    if (to == _offset) return;
    if (attached) _offset.removeListener(_scrolled);
    _offset = to;
    if (attached) _offset.addListener(_scrolled);
    markNeedsLayout();
  }

  ValueListenable<double> _top;
  set top(ValueListenable<double> to) {
    if (to == _top) return;
    if (attached) _top.removeListener(markNeedsLayout);
    _top = to;
    if (attached) _top.addListener(markNeedsLayout);
    markNeedsLayout();
  }

  double _low, _gap;
  set low(double to) {
    if (to == _low) return;
    _low = to;
    markNeedsLayout();
  }

  set gap(double to) {
    if (to == _gap) return;
    _gap = to;
    markNeedsLayout();
  }

  int? _from;
  set from(int? to) {
    if (to == _from) return;
    _from = to;
    markNeedsLayout();
  }

  bool _holds;
  set holds(bool to) => _holds = to;

  void _scrolled() {
    markNeedsPaint();
    markNeedsSemanticsUpdate();
  }

  @override
  void attach(PipelineOwner owner) {
    super.attach(owner);
    _offset.addListener(_scrolled);
    _top.addListener(markNeedsLayout);
  }

  @override
  void detach() {
    _offset.removeListener(_scrolled);
    _top.removeListener(markNeedsLayout);
    super.detach();
  }

  @override
  void setupParentData(RenderBox child) {
    if (child.parentData is! _Place) child.parentData = _Place();
  }

  @override
  bool get isRepaintBoundary => true;
  @override
  bool get sizedByParent => true;
  @override
  Size computeDryLayout(BoxConstraints constraints) => constraints.biggest;

  /// Where the first turn stands, and where it stood before.
  double _line = 0;
  RenderBox? _first;

  /// What is left for the conversation between the picture and the bar.
  double get room => max(0, size.height - _low - _line);

  static _Place _of(RenderBox child) => child.parentData! as _Place;

  @override
  void performLayout() {
    final all = getChildrenAsList(), wide = BoxConstraints.tightFor(width: size.width), old = _line;
    for (final c in all) {
      c.layout(wide, parentUsesSize: true);
    }
    _line = _top.value + _gap;
    final at = all.isEmpty ? -1 : (_from ?? _fit(all)).clamp(0, all.length - 1), first = at < 0 ? null : all[at];

    // At rest it goes with the picture. In every other case what is seen first keeps its place.
    RenderBox? held;
    var was = 0.0;
    if (_first != null && (_offset.pixels != 0 || first != _first && _from != null)) {
      for (final c in all) {
        final y = _of(c).y;
        if (y == null || y + c.size.height <= _offset.pixels - _gap) continue;
        held = c;
        was = y;
        break;
      }
    }
    var y = 0.0;
    for (var i = max(0, at); i < all.length; i++) {
      _of(all[i]).y = y;
      y += all[i].size.height;
    }
    final end = y;
    y = 0;
    for (var i = at - 1; i >= 0; i--) {
      _of(all[i]).y = y -= all[i].size.height;
    }
    if (held != null) {
      final by = _of(held).y! - was + (_holds ? _line - old : 0);
      if (by != 0) _offset.correctBy(by);
    }
    if (_from == null && at >= 0 && onFit != null) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (attached && _from == null) onFit?.call(at);
      });
    }
    _first = first;
    for (var i = 0; i < 5; i++) {
      if (_offset.applyViewportDimension(room) && _offset.applyContentDimensions(min(0, y), max(0, end - room))) break;
    }
  }

  int _fit(List<RenderBox> all) {
    var i = all.length - 1;
    while (i > 0 && all[i].size.height < 1) {
      i--;
    }
    var left = room - all.skip(i).fold(0.0, (h, c) => h + c.size.height);
    while (i > 0 && (left -= all[i - 1].size.height) >= 0) {
      i--;
    }
    return i;
  }

  Offset _at(RenderBox child) => Offset(0, _line + (_of(child).y ?? 0) - _offset.pixels);

  Rect get _seen => Rect.fromLTRB(0, min(_top.value, size.height), size.width, size.height);

  @override
  void applyPaintTransform(RenderBox child, Matrix4 transform) {
    final at = _at(child);
    transform.translateByDouble(at.dx, at.dy, 0, 1);
  }

  final _clip = LayerHandle<ClipRectLayer>();

  @override
  void paint(PaintingContext context, Offset offset) {
    final seen = _seen;
    _clip.layer = context.pushClipRect(needsCompositing, offset, seen, (context, offset) {
      for (var c = firstChild; c != null; c = childAfter(c)) {
        final at = _at(c);
        if (at.dy < seen.bottom && at.dy + c.size.height > seen.top) context.paintChild(c, at + offset);
      }
    }, oldLayer: _clip.layer);
  }

  @override
  void dispose() {
    _clip.layer = null;
    super.dispose();
  }

  @override
  bool hitTestChildren(BoxHitTestResult result, {required Offset position}) {
    if (!_seen.contains(position)) return false;
    for (var c = lastChild; c != null; c = childBefore(c)) {
      final child = c,
          hit = result.addWithPaintOffset(
            offset: _at(child),
            position: position,
            hitTest: (result, at) => child.hitTest(result, position: at),
          );
      if (hit) return true;
    }
    return false;
  }

  // For the screen reader, and for whatever takes the focus.

  @override
  Rect describeApproximatePaintClip(RenderObject child) => _seen;
  @override
  Rect describeSemanticsClip(RenderObject? child) => _seen.inflate(RenderAbstractViewport.defaultCacheExtent);

  @override
  RevealedOffset getOffsetToReveal(RenderObject target, double alignment, {Rect? rect, Axis? axis}) {
    final part = rect ?? target.paintBounds;
    if (target == this) return RevealedOffset(offset: _offset.pixels, rect: part);
    final now = MatrixUtils.transformRect(target.getTransformTo(this), part), y = now.top - _line + _offset.pixels;
    final to = y - (room - now.height) * alignment;
    return RevealedOffset(offset: to, rect: now.shift(Offset(0, _offset.pixels - to)));
  }

  @override
  void showOnScreen({RenderObject? descendant, Rect? rect, Duration duration = Duration.zero, Curve curve = Curves.ease}) {
    if (!_offset.allowImplicitScrolling) return super.showOnScreen(descendant: descendant, rect: rect, duration: duration, curve: curve);
    final to = RenderViewportBase.showInViewport(descendant: descendant, viewport: this, offset: _offset, rect: rect, duration: duration, curve: curve);
    super.showOnScreen(rect: to, duration: duration, curve: curve);
  }
}
