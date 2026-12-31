import 'dart:math';

import 'package:flutter/widgets.dart';

/// Where the picture of a computer stands on a phone, in points of a phone that is 412 wide and has a status bar of 36. Home and the session both take
/// it from here, so that it does not move by one point when one becomes the other.
const pictureLeft = 12.0, pictureTop = 92.0, pictureWide = 388.0, corner = 10.0;

/// The line with the name and the signs, between the status bar and the picture.
const headHigh = 56.0;

/// No picture at rest is higher than this. A screen that stands on its end becomes narrower and has its light on both sides.
const pictureMost = 340.0;

/// The whole picture at rest. `k` is the scale of the phone, `aspect` the width of the computer's screen divided by its height.
Rect pictureAtRest(Size phone, EdgeInsets safe, double k, double aspect) {
  final most = Size(phone.width - 2 * pictureLeft * k, pictureMost * k);
  final wide = min(most.width, most.height * aspect);
  return Rect.fromLTWH((phone.width - wide) / 2, safe.top + headHigh * k, wide, wide / aspect);
}
