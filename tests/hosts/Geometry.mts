import { Point, Rect, Size, center, frame, resized } from "./Geometry.mjs";

const rect: Rect = frame(new Point(3, 4), new Size(-5, 6));
const point: Point = center(rect);
const size: Size = resized(rect, 0.5);
// @ts-expect-error Points are immutable.
point.x = 1;
// @ts-expect-error Sizes are immutable.
size.width = 1;
// @ts-expect-error A size cannot be used as an origin.
frame(size, point);
