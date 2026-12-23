/** A press that travelled less than this is a click, even though framer-motion starts a drag at 3 px. */
const CLICK_SLOP_PX = 12;

interface Point { clientX: number; clientY: number }

export function isClick(press: Point | null, release: Point): boolean {
  return !press || Math.hypot(release.clientX - press.clientX, release.clientY - press.clientY) < CLICK_SLOP_PX;
}
