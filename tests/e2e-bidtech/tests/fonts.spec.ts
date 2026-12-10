// The organisation's font library: an administrator adds a font at /admin/fonts, and the editor in
// the browser loads it, so text in that family is laid out with it there too. The font is the
// brand font the image build downloaded (run.sh copies it to state/brand-font.ttf): it isn't one of
// the editor's own, so finding its family in the editor means the page loaded it from the library.
import { test, expect } from "@playwright/test";
import * as fs from "node:fs";
import { ADMIN, run, signIn, openEditor, run_, newDesign } from "./helpers";

const FONT = "state/brand-font.ttf";
const FAMILY = "Plus Jakarta Sans";

test("an administrator adds a font and the editor in the browser uses it", async ({ page }) => {
  expect(fs.existsSync(FONT), `${FONT}: build the images first (local.sh build), run.sh copies the font`).toBe(true);
  await signIn(page, ADMIN.email, ADMIN.password);
  await page.goto("/admin/fonts");
  await expect(page.getByRole("heading", { name: "Fonts", level: 1 })).toBeVisible();
  // A run before this one may have added it already: the same file is kept once.
  const card = page.getByRole("listitem").filter({ hasText: FAMILY });
  if ((await card.count()) === 0) {
    const add = page.getByText("Add a font", { exact: true });
    if (!(await page.getByLabel(/Our licence lets us use these fonts/).isVisible())) await add.click();
    await page.getByLabel("Font files (TTF, OTF, TTC or OTC)").setInputFiles({ name: "PlusJakartaSans.ttf", mimeType: "font/ttf", buffer: fs.readFileSync(FONT) });
    await page.getByLabel(/Our licence lets us use these fonts/).check();
    await page.getByRole("button", { name: "Add", exact: true }).click();
  }
  await expect(card.first()).toBeVisible();
  // Each card shows the font itself: its face loads from the library.
  await expect
    .poll(() => page.evaluate(async () => { await document.fonts.ready; return [...document.fonts].filter((f) => f.family.includes("lib-")).map((f) => f.status); }), { timeout: 15_000 })
    .toContain("loaded");

  await page.goto("/");
  const url = await newDesign(page, `Fonts ${run}`);
  await openEditor(page, url);
  await expect
    .poll(async () => JSON.stringify(await run_(page, "text.fonts", {})), { timeout: 60_000, intervals: [1000] })
    .toContain(FAMILY);
});
