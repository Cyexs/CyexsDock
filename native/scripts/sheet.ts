// Puts the raw BGRA pictures the `picture_` tests draw (NP_SHOTS) on one sheet:
// bun scripts/sheet.ts <folder> <out.png> [columns] [name ...]
import { readdirSync, readFileSync, writeFileSync } from "fs";
import { deflateSync, crc32 } from "zlib";

const [dir, out, cols = "2", ...only] = process.argv.slice(2);
const files = readdirSync(dir).filter((f) => /\d+x\d+/.test(f) && (!only.length || only.some((o) => f.includes(o))));
const pics = files.map((f) => {
  const [, w, h] = f.match(/(\d+)x(\d+)/)!.map(Number);
  return { w, h, px: readFileSync(`${dir}/${f}`) };
});
const n = Number(cols), gap = 24, cw = Math.max(...pics.map((p) => p.w)) + gap;
const rows: number[] = [];
pics.forEach((p, i) => (rows[Math.floor(i / n)] = Math.max(rows[Math.floor(i / n)] ?? 0, p.h + gap)));
const W = cw * Math.min(n, pics.length) + gap, H = rows.reduce((a, b) => a + b, gap);
const raw = Buffer.alloc((W * 3 + 1) * H);
const at = (x: number, y: number) => y * (W * 3 + 1) + 1 + x * 3;
for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) raw.set([34 + (x * 14) / W, 30, 40 - (y * 8) / H], at(x, y));
pics.forEach((p, i) => {
  const x0 = gap + (i % n) * cw, y0 = gap + rows.slice(0, Math.floor(i / n)).reduce((a, b) => a + b, 0);
  for (let y = 0; y < p.h; y++) for (let x = 0; x < p.w; x++) {
    const s = (y * p.w + x) * 4, d = at(x0 + x, y0 + y), keep = 1 - p.px[s + 3] / 255;
    for (let c = 0; c < 3; c++) raw[d + c] = Math.min(255, p.px[s + 2 - c] + raw[d + c] * keep);
  }
});
const chunk = (t: string, b: Buffer) => {
  const body = Buffer.concat([Buffer.from(t), b]), o = Buffer.alloc(8 + body.length);
  o.writeUInt32BE(b.length); body.copy(o, 4); o.writeUInt32BE(crc32(body), 4 + body.length);
  return o;
};
const head = Buffer.alloc(13); head.writeUInt32BE(W, 0); head.writeUInt32BE(H, 4); head.set([8, 2, 0, 0, 0], 8);
writeFileSync(out, Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", head), chunk("IDAT", deflateSync(raw)), chunk("IEND", Buffer.alloc(0))]));
console.log(files.join("\n"), W, H);
