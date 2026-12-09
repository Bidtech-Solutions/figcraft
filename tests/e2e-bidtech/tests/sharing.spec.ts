// Sharing from the portal's pages, as an owner and the person they share with see it: someone who
// may only view can't change the file, and taking their access away cuts them off at once.
import { test, expect } from "@playwright/test";
import { ADMIN, run, context, signIn, peers, openEditor, run_, docText, addPerson, acceptInvite } from "./helpers";

test("a viewer can't edit, and removing their access cuts their open editor", async ({ page, browser }) => {
  const cy = { email: `cy-${run}@example.com`, name: `Cy ${run}`, password: "cy's long password" };
  const fileName = `Brief ${run}`;
  await signIn(page, ADMIN.email, ADMIN.password);
  const invite = await addPerson(page, cy);

  // A new file at the administrator's top level, shared with Cy as a viewer from its share page.
  await page.goto("/");
  await page.getByLabel("New file").fill(fileName);
  await Promise.all([page.waitForURL(/\/app\/\?file=/, { waitUntil: "commit" }), page.locator('form[action="/files"]').getByRole("button", { name: "Create" }).click()]);
  const fileUrl = new URL(page.url()).pathname + new URL(page.url()).search;
  await page.goto("/");
  await page.getByRole("link", { name: `Share ${fileName}` }).click();
  await expect(page.getByRole("heading", { name: fileName })).toBeVisible();
  await page.getByLabel("Add a person by email").fill(cy.email);
  await page.locator("#grant-role").selectOption("viewer");
  await page.getByRole("button", { name: "Add", exact: true }).first().click();
  const cyRow = page.getByRole("row", { name: new RegExp(cy.email) });
  await expect(cyRow).toBeVisible();
  const sharePage = page.url();

  const cyContext = await context(browser);
  const cyPage = await acceptInvite(cyContext, invite, cy);
  await expect(cyPage.getByRole("link", { name: fileName, exact: true })).toBeVisible();
  const cyPeers = await openEditor(cyPage, fileUrl);
  expect(cyPeers.access).toBe("view");

  // The owner's edits reach Cy; Cy's own are refused, and never reach the owner.
  await openEditor(page, fileUrl);
  const made = await run_(page, "shape.rectangle", { x: 200, y: 20, width: 80, height: 40 });
  await run_(page, "node.set", { ids: [made.id], props: { name: `Owner's ${run}` } });
  await expect.poll(async () => docText(cyPage)).toContain(`Owner's ${run}`);
  await expect(run_(cyPage, "node.set", { ids: [made.id], props: { name: `Cy's ${run}` } })).rejects.toThrow();
  await expect(run_(cyPage, "shape.rectangle", { x: 0, y: 0, width: 50, height: 50 })).rejects.toThrow();
  await run_(page, "node.set", { ids: [made.id], props: { name: `Card ${run}` } });
  await expect.poll(async () => docText(cyPage)).toContain(`Card ${run}`);
  expect(await docText(page)).not.toContain(`Cy's ${run}`);

  // Removing Cy's access on the share page disconnects Cy's editor, and the file no longer opens.
  await page.goto(sharePage);
  await page.getByRole("row", { name: new RegExp(cy.email) }).getByRole("button", { name: "Remove" }).click();
  await expect(page.getByRole("row", { name: new RegExp(cy.email) })).toHaveCount(0);
  await expect.poll(async () => (await peers(cyPage))?.status, { timeout: 30_000 }).not.toBe("live");
  const again = await cyPage.goto(fileUrl);
  expect(again?.status()).toBe(404);
  await cyContext.close();
});
