// The portal and the editor as people use them, on the local stack (packaging/bidtech/dev/local.sh).
// run.sh runs everything not tagged @after-restart, restarts the portal's container, then runs
// @after-restart. The editor is a canvas: these tests drive it through its control channel
// (`?control`, window.figcraft: apps/figcraft-web/src/api.rs), as an agent would.
import { test, expect } from "@playwright/test";
import { ADMIN, run, save, load, context, signIn, peers, openEditor, run_, docText, addPerson, acceptInvite } from "./helpers";

test.describe.serial("the portal", () => {
  let fileUrl = "";
  const folder = `Campaign ${run}`;
  const rectName = `Banner ${run}`;

  test("signing in shows your files, and a wrong password doesn't", async ({ page }) => {
    await page.goto("/login");
    await page.getByLabel("Email").fill(ADMIN.email);
    await page.getByLabel("Password", { exact: true }).fill("not the password at all");
    await page.getByRole("button", { name: "Sign in" }).click();
    await expect(page.getByRole("alert")).toContainText("wrong");
    await signIn(page, ADMIN.email, ADMIN.password);
  });

  test("a folder and a file in it are made from the file list", async ({ page }) => {
    await signIn(page, ADMIN.email, ADMIN.password);
    await page.getByLabel("New folder").fill(folder);
    await page.locator('form[action="/folders"]').getByRole("button", { name: "Create" }).click();
    await expect(page.getByRole("heading", { name: folder })).toBeVisible();
    await page.getByLabel("New file").fill(`Poster ${run}`);
    // Don't wait for the editor to load here: only its address is needed.
    await Promise.all([page.waitForURL(/\/app\/\?file=/, { waitUntil: "commit" }), page.locator('form[action="/files"]').getByRole("button", { name: "Create" }).click()]);
    fileUrl = new URL(page.url()).pathname + new URL(page.url()).search;
    await page.goto("/");
    await page.getByRole("link", { name: folder, exact: true }).click();
    await expect(page.getByRole("link", { name: `Poster ${run}`, exact: true })).toBeVisible();
  });

  test("the editor opens the file live, under the account's name, able to edit", async ({ page }) => {
    await signIn(page, ADMIN.email, ADMIN.password);
    const p = await openEditor(page, fileUrl);
    expect(p.access).toBe("edit");
    expect(p.name).toBe(ADMIN.name);
  });

  test("two people in the same file see each other's changes", async ({ page, browser }) => {
    // The administrator adds Bo and makes Bo an administrator too (sharing.spec.ts shares a file
    // with someone who may only view it).
    const bo = { email: `bo-${run}@example.com`, name: `Bo ${run}`, password: "bo's long password" };
    await signIn(page, ADMIN.email, ADMIN.password);
    const invite = await addPerson(page, bo);
    await page.getByRole("row", { name: new RegExp(bo.email) }).getByRole("button", { name: "Make administrator" }).click();
    await expect(page.getByRole("row", { name: new RegExp(bo.email) })).toContainText("Administrator");

    const boContext = await context(browser);
    const boPage = await acceptInvite(boContext, invite, bo);

    await openEditor(page, fileUrl);
    const boPeers = await openEditor(boPage, fileUrl);
    expect(boPeers.name).toBe(bo.name);
    await expect.poll(async () => (await peers(page)).peers.map((x: any) => x.name)).toContain(bo.name);

    // Ada draws; Bo sees it, renames it; Ada sees the name.
    const made = await run_(page, "shape.rectangle", { x: 10, y: 10, width: 120, height: 60 });
    const id = made.id;
    expect(typeof id === "string" || typeof id === "number").toBe(true);
    await expect.poll(async () => docText(boPage)).toContain(`${id}`);
    await run_(boPage, "node.set", { ids: [id], props: { name: rectName } });
    await expect.poll(async () => docText(page)).toContain(rectName);
    // Saved on the server before the restart.
    await expect.poll(async () => (await peers(page)).upload?.stage).toBe("saved");
    await boContext.close();
    save({ fileUrl, folder, rectName });
  });
});

test("@after-restart the folder, the file and its changes are still there", async ({ page }) => {
  const s = load();
  await signIn(page, ADMIN.email, ADMIN.password);
  await page.getByRole("link", { name: s.folder, exact: true }).click();
  await expect(page.getByRole("heading", { name: s.folder })).toBeVisible();
  await openEditor(page, s.fileUrl);
  await expect.poll(async () => docText(page)).toContain(s.rectName);
});
