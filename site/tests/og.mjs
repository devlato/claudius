// Draws the site's social card, site/og.png (1200 × 630), from tests/og.html in Chromium:
//   node tests/og.mjs      (in site/)
import { chromium } from "@playwright/test";
import { fileURLToPath } from "node:url";

const here = (path) => fileURLToPath(new URL(path, import.meta.url));
const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 1200, height: 630 } });
await page.goto(`file://${here("./og.html")}`);
await page.evaluate(() => document.fonts.ready);
await page.screenshot({ path: here("../og.png") });
await browser.close();
