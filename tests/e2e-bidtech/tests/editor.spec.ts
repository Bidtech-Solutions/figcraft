// The editor keeps to the portal: edits save themselves and Save downloads nothing, a document
// made in the editor becomes a portal file and opens from there, and closing the file (as Home
// does) goes back to the portal's home page.
import { test, expect, type Page } from "@playwright/test";
import { ADMIN, run, signIn, openEditor, newDesign, run_, peers, filesSection } from "./helpers";

/** Run `id` in the editor; the page may leave while it runs. */
async function runLeaving(page: Page, id: string) {
  await page.evaluate((i) => (window as any).figcraft.execute(i, {}), id).catch(() => {});
}

test("the editor keeps every file on the portal", async ({ page }) => {
  await signIn(page, ADMIN.email, ADMIN.password);
  const fileUrl = await newDesign(page, `Plan ${run}`);
  await openEditor(page, fileUrl);
  // The loading screen covered the app until the file was in, and is gone now.
  await expect(page.locator("#figcraft_loading")).toHaveCount(0);
  const downloads: string[] = [];
  page.on("download", (d) => downloads.push(d.suggestedFilename()));

  // An edit saves itself; Save downloads nothing.
  await run_(page, "shape.rectangle", { x: 40, y: 40, width: 120, height: 80 });
  await expect.poll(async () => (await peers(page)).upload?.stage).toBe("saved");
  await page.locator("canvas").click({ position: { x: 700, y: 450 } });
  await page.keyboard.press("Control+S");
  await page.waitForTimeout(3000);
  expect(downloads).toEqual([]);

  // A new design made in the editor goes to the portal, and the page opens it from there.
  const before = new URL(page.url()).searchParams.get("file");
  await runLeaving(page, "file.new");
  await page.waitForURL((u) => u.pathname === "/app/" && !!u.searchParams.get("file") && u.searchParams.get("file") !== before);
  const made = new URL(page.url()).searchParams.get("file")!;
  await page.goto("/");
  await expect(filesSection(page).locator(`a.name[href="/app/?file=${made}"]`)).toBeVisible();

  // Closing the file goes back to the portal's home page.
  await openEditor(page, `/app/?file=${made}`);
  await runLeaving(page, "file.close");
  await page.waitForURL((u) => u.pathname === "/");
  await expect(page.getByRole("heading", { name: "My files" })).toBeVisible();
  expect(downloads).toEqual([]);
});
