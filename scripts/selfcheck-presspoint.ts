// Self-check for click vs drag: bun scripts/selfcheck-presspoint.ts
import { isClick } from "../src/pressPoint.ts";

const at = (clientX: number, clientY: number) => ({ clientX, clientY });
const ok = (cond: boolean, m: string) => {
  if (!cond) {
    console.error("FAIL", m);
    process.exit(1);
  }
};
ok(isClick(at(80, 80), at(80, 80)), "still press");
ok(isClick(at(80, 80), at(84, 82)), "a slip past framer-motion's 3 px is still a click");
ok(!isClick(at(80, 80), at(110, 80)), "a real drag is not a click");
ok(isClick(null, at(5, 5)), "no recorded press");
console.log("press point ok");
