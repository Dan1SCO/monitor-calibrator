// Pictures and layout checks of the demo reports, run after `cargo run -- report-demo`:
//   npx -y -p playwright@1.65.1 node scripts/report-pictures.mjs
// Fails when any page scrolls sideways at a phone width, or when "For the curious" does not open.
import { createHash } from "node:crypto";
import { existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { delimiter, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

// `npx -p` puts the package's bin folder on PATH but not on the module path: load it from beside that folder.
const bin = process.env.PATH.split(delimiter).find((p) => existsSync(join(p, "..", "playwright")));
const { chromium } = createRequire(join(bin ?? ".", "..", "x.js"))("playwright");

const root = resolve(import.meta.dirname, "..");
const pages = join(root, "docs", "report-demo");
const out = join(root, "docs", "screens", "report");
// Phone widths, the folded and opened iPhone Duo, a laptop.
const widths = [320, 360, 390, 466, 669, 1280];
const shots = { 390: "full", 1280: "top" };

const browser = await chromium.launch();
const failures = [];
for (const file of readdirSync(pages).filter((f) => f.endsWith(".html"))) {
  const url = pathToFileURL(join(pages, file)).href;
  const name = file.replace(/\.html$/, "");
  for (const scheme of ["light", "dark"]) {
    for (const width of widths) {
      const page = await browser.newPage({ viewport: { width, height: 844 }, colorScheme: scheme });
      await page.goto(url);
      const { scroll, client } = await page.evaluate(() => ({
        scroll: document.documentElement.scrollWidth,
        client: document.documentElement.clientWidth,
      }));
      if (scroll > client) failures.push(`${file} ${scheme} ${width}: ${scroll} wide in ${client}`);
      if (shots[width]) {
        await page.screenshot({
          path: join(out, `${name}-${width}-${scheme}.png`),
          fullPage: shots[width] === "full",
        });
      }
      if (width === 390 && scheme === "light") {
        await page.click("summary");
        const open = await page.evaluate(() => document.querySelector("details").open);
        if (!open) failures.push(`${file}: "For the curious" did not open`);
      }
      await page.close();
    }
  }
}
await browser.close();
// What the pictures were taken of; `report-demo --check` fails when a report no longer matches it.
const manifest = {};
for (const file of readdirSync(pages).filter((f) => f.endsWith(".html")).sort()) {
  manifest[file] = createHash("sha256").update(readFileSync(join(pages, file))).digest("hex");
}
writeFileSync(join(out, "manifest.json"), JSON.stringify(manifest, null, 2) + "\n");
if (failures.length) {
  console.error(failures.join("\n"));
  process.exit(1);
}
console.log("every report fits 320 to 1280 wide in both themes, and its details open");
