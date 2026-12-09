// The portal and the editor as people use them, on the local stack (packaging/bidtech/dev/local.sh).
// run.sh runs everything not tagged @after-restart, restarts the portal's container, then runs
// @after-restart. The editor is a canvas: these tests drive it through its control channel
// (`?control`, window.figcraft: apps/figcraft-web/src/api.rs), as an agent would.
import { test, expect, type Page, type Browser } from "@playwright/test";
import * as fs from "node:fs";

const ADMIN = { email: "admin@example.com", password: process.env.E2E_ADMIN_PASSWORD ?? "local-test-password", name: "Administrator" };
// What the first run leaves for the run after the restart (outside Playwright's output folder,
// which each run empties).
const STATE = "state/run.json";
const run = process.env.E2E_RUN ?? `${Date.now()}`;

type State = { fileUrl: string; folder: string; rectName: string };

function save(s: State) {
  fs.mkdirSync("state", { recursive: true });
  fs.writeFileSync(STATE, JSON.stringify(s));
}

function load(): State {
  return JSON.parse(fs.readFileSync(STATE, "utf8")) as State;
}

async function context(browser: Browser) {
  // A context of our own doesn't inherit the config's `use`.
  return browser.newContext({ baseURL: "https://figcraft.localhost", ignoreHTTPSErrors: true, locale: "en-US" });
}

async function signIn(page: Page, email: string, password: string) {
  await page.goto("/login");
  await page.getByLabel("Email").fill(email);
  await page.getByLabel("Password", { exact: true }).fill(password);
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page.getByRole("heading", { name: "My files" })).toBeVisible();
}

/** `collab.peers` of the editor in `page` (null until the page's API answers). */
async function peers(page: Page): Promise<any> {
  return page.evaluate(async () => {
    const f = (window as any).figcraft;
    if (!f) return null;
    try {
      return await f.execute("collab.peers", {});
    } catch {
      return null;
    }
  });
}

/** Open the editor page `url` with its control channel and wait until it is in the file live. */
async function openEditor(page: Page, url: string) {
  await page.goto(`${url}&control&webgl`);
  await expect.poll(async () => (await peers(page))?.status, { timeout: 150_000, intervals: [1000] }).toBe("live");
  return peers(page);
}

async function run_(page: Page, id: string, params: object): Promise<any> {
  return page.evaluate(([i, p]) => (window as any).figcraft.execute(i, p), [id, params] as const);
}

/** The document's text (names included), as the editor in `page` has it now. */
async function docText(page: Page): Promise<string> {
  return page.evaluate(async () => JSON.stringify(await (window as any).figcraft.inspect()));
}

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
    await page.getByRole("link", { name: folder }).click();
    await expect(page.getByRole("link", { name: `Poster ${run}` })).toBeVisible();
  });

  test("the editor opens the file live, under the account's name, able to edit", async ({ page }) => {
    await signIn(page, ADMIN.email, ADMIN.password);
    const p = await openEditor(page, fileUrl);
    expect(p.access).toBe("edit");
    expect(p.name).toBe(ADMIN.name);
  });

  test("two people in the same file see each other's changes", async ({ page, browser }) => {
    // Ada (the administrator) adds Bo and makes Bo an administrator too (phase 1 has no sharing
    // page yet: phase 2 tests a viewer).
    const bo = { email: `bo-${run}@example.com`, name: `Bo ${run}`, password: "bo's long password" };
    await signIn(page, ADMIN.email, ADMIN.password);
    await page.goto("/admin/people");
    await page.getByLabel("Email").fill(bo.email);
    await page.getByLabel("Name", { exact: true }).fill(bo.name);
    await page.getByRole("button", { name: "Add", exact: true }).click();
    const invite = (await page.locator("code.link").innerText()).trim();
    expect(invite).toContain("/invite/");
    await page.getByRole("row", { name: new RegExp(bo.email) }).getByRole("button", { name: "Make administrator" }).click();
    await expect(page.getByRole("row", { name: new RegExp(bo.email) })).toContainText("Administrator");

    const boContext = await context(browser);
    const boPage = await boContext.newPage();
    await boPage.goto(new URL(invite).pathname);
    await boPage.getByLabel("Your name").fill(bo.name);
    await boPage.getByLabel("New password").fill(bo.password);
    await boPage.getByLabel("Repeat the password").fill(bo.password);
    await boPage.getByRole("button", { name: "Save and sign in" }).click();
    await expect(boPage.getByRole("heading", { name: "My files" })).toBeVisible();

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
  await page.getByRole("link", { name: s.folder }).click();
  await expect(page.getByRole("heading", { name: s.folder })).toBeVisible();
  await openEditor(page, s.fileUrl);
  await expect.poll(async () => docText(page)).toContain(s.rectName);
});
