// 메인 엔트리 청크 크기 회귀 가드.
// `npm run build` 후 dist/assets/index-*.js 중 가장 큰 파일을 검사한다.
// 성능 최적화(Phase 151–156) 이후 911 kB 수준 — 1,000 kB를 넘으면 CI 실패.
import fs from "node:fs";
import path from "node:path";

const assetsDir = path.resolve("dist", "assets");
const limitKb = Number(process.env.LUM_BUNDLE_LIMIT_KB ?? 1000);

if (!fs.existsSync(assetsDir)) {
  console.error(`[bundle-check] dist/assets가 없습니다. 먼저 npm run build를 실행하세요.`);
  process.exit(1);
}

const candidates = fs
  .readdirSync(assetsDir)
  .filter((name) => /^index-.*\.js$/.test(name))
  .map((name) => {
    const full = path.join(assetsDir, name);
    return { name, size: fs.statSync(full).size };
  })
  .sort((a, b) => b.size - a.size);

if (candidates.length === 0) {
  console.error("[bundle-check] index-*.js 청크를 찾지 못했습니다.");
  process.exit(1);
}

const largest = candidates[0];
const kb = largest.size / 1000;
console.log(
  `[bundle-check] ${largest.name}: ${kb.toFixed(1)} kB (limit ${limitKb} kB)`,
);

if (kb > limitKb) {
  console.error(
    `[bundle-check] 메인 번들이 상한을 초과했습니다: ${kb.toFixed(1)} kB > ${limitKb} kB`,
  );
  process.exit(1);
}
