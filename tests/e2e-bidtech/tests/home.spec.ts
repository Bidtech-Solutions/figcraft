// The home page: what you opened last comes back under Recents with a picture of it, and moving a
// file to the trash, or deleting it forever there, asks first.
import { test, expect } from "@playwright/test";
import { ADMIN, run, signIn, openEditor, run_, peers, newDesign } from "./helpers";

test("recents, pictures, and the trash asking first", async ({ page }) => {
  const name = `Flyer ${run}`;
  await signIn(page, ADMIN.email, ADMIN.password);
  const fileUrl = await newDesign(page, name);
  await openEditor(page, fileUrl);
  await run_(page, "shape.rectangle", { x: 0, y: 0, width: 300, height: 200 });
  await expect.poll(async () => (await peers(page)).upload?.stage).toBe("saved");

  // Back home: it is under Recents, with a picture of the rectangle once nobody is in the file
  // (the picture is made then).
  await page.goto("/");
  const recents = page.locator("h2", { hasText: "Recents" }).locator("xpath=following-sibling::ul[1]");
  const card = recents.locator("li.item", { has: page.getByRole("link", { name, exact: true }) });
  await expect(card).toBeVisible();
  await expect
    .poll(
      async () => {
        await page.reload();
        const img = card.locator(".thumb img");
        await img.evaluate((i: HTMLImageElement) => i.decode().catch(() => {}));
        return img.evaluate((i: HTMLImageElement) => i.naturalWidth);
      },
      { timeout: 90_000, intervals: [3000] },
    )
    .toBeGreaterThan(1);

  // Move to trash asks first: Cancel keeps it, confirming moves it.
  const files = page.locator("h2", { hasText: /^Files$/ }).locator("xpath=following-sibling::ul[1]");
  const mine = files.locator("li.item", { has: page.getByRole("link", { name, exact: true }) });
  await mine.getByRole("button", { name: `Move ${name} to trash` }).click();
  const ask = page.getByRole("dialog", { name: `Move ${name} to the trash?` });
  await expect(ask).toBeVisible();
  await ask.getByRole("button", { name: "Cancel" }).click();
  await expect(ask).toBeHidden();
  await expect(mine).toBeVisible();
  await mine.getByRole("button", { name: `Move ${name} to trash` }).click();
  await ask.getByRole("button", { name: "Move to trash" }).click();
  await expect(page.getByRole("link", { name, exact: true })).toHaveCount(0);

  // In the trash, Delete forever asks too.
  await page.goto("/trash");
  await page.getByRole("button", { name: `Delete ${name} forever` }).click();
  const forever = page.getByRole("dialog", { name: `Delete ${name} forever?` });
  await expect(forever).toBeVisible();
  await forever.getByRole("button", { name: "Delete forever" }).click();
  await expect(page.getByText(name)).toHaveCount(0);
});
