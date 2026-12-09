// What the browser tests share: the administrator, sign-in, people, and the editor's control
// channel.
import { expect, type Page, type Browser, type BrowserContext } from "@playwright/test";
import * as fs from "node:fs";

export const ADMIN = { email: "admin@example.com", password: process.env.E2E_ADMIN_PASSWORD ?? "local-test-password", name: "Administrator" };
// What the first run leaves for the run after the restart (outside Playwright's output folder,
// which each run empties).
const STATE = "state/run.json";
export const run = process.env.E2E_RUN ?? `${Date.now()}`;

export type State = { fileUrl: string; folder: string; rectName: string };

export function save(s: State) {
  fs.mkdirSync("state", { recursive: true });
  fs.writeFileSync(STATE, JSON.stringify(s));
}

export function load(): State {
  return JSON.parse(fs.readFileSync(STATE, "utf8")) as State;
}

export async function context(browser: Browser) {
  // A context of our own doesn't inherit the config's `use`.
  return browser.newContext({ baseURL: "https://figcraft.localhost", ignoreHTTPSErrors: true, locale: "en-US" });
}

export async function signIn(page: Page, email: string, password: string) {
  await page.goto("/login");
  await page.getByLabel("Email").fill(email);
  await page.getByLabel("Password", { exact: true }).fill(password);
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page.getByRole("heading", { name: "My files" })).toBeVisible();
}

/** `collab.peers` of the editor in `page` (null until the page's API answers). */
export async function peers(page: Page): Promise<any> {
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
export async function openEditor(page: Page, url: string) {
  await page.goto(`${url}&control&webgl`);
  await expect.poll(async () => (await peers(page))?.status, { timeout: 150_000, intervals: [1000] }).toBe("live");
  return peers(page);
}

export async function run_(page: Page, id: string, params: object): Promise<any> {
  return page.evaluate(([i, p]) => (window as any).figcraft.execute(i, p), [id, params] as const);
}

/** The document's text (names included), as the editor in `page` has it now. */
export async function docText(page: Page): Promise<string> {
  return page.evaluate(async () => JSON.stringify(await (window as any).figcraft.inspect()));
}

/** On a file list (home or a folder): a new folder named `name`; the page is then the folder's. */
export async function newFolder(page: Page, name: string) {
  await page.locator("summary", { hasText: "New folder" }).click();
  await page.getByLabel("Folder name").fill(name);
  await page.getByRole("button", { name: "Create folder" }).click();
  await expect(page.getByRole("heading", { name })).toBeVisible();
}

/** On a file list: a new design file named `name` there (made Untitled, as FigCraft does, then
 * renamed on its share page). Its editor address, which isn't waited for. */
export async function newDesign(page: Page, name: string): Promise<string> {
  await Promise.all([page.waitForURL(/\/app\/\?file=/, { waitUntil: "commit" }), page.getByRole("button", { name: /^New design file/ }).click()]);
  const url = new URL(page.url());
  await page.goto(`/file/${url.searchParams.get("file")}/share`);
  await page.getByLabel("Name", { exact: true }).fill(name);
  await page.getByRole("button", { name: "Rename" }).click();
  await expect(page.getByRole("heading", { name })).toBeVisible();
  return url.pathname + url.search;
}

/** The Files section of a file list (a file opened lately is under Recents too). */
export function filesSection(page: Page) {
  return page.locator("h2", { hasText: /^Files$/ }).locator("xpath=following-sibling::ul[1]");
}

export type Person = { email: string; name: string; password: string };

/** As an administrator on `page`: add `who` and return their invite link. */
export async function addPerson(page: Page, who: Person): Promise<string> {
  await page.goto("/admin/people");
  await page.getByLabel("Email").fill(who.email);
  await page.getByLabel("Name", { exact: true }).fill(who.name);
  await page.getByRole("button", { name: "Add", exact: true }).click();
  const invite = (await page.locator("code.link").innerText()).trim();
  expect(invite).toContain("/invite/");
  return invite;
}

/** Use `invite` in a new page of `ctx` as `who`: the page, signed in. */
export async function acceptInvite(ctx: BrowserContext, invite: string, who: Person): Promise<Page> {
  const page = await ctx.newPage();
  await page.goto(new URL(invite).pathname);
  await page.getByLabel("Your name").fill(who.name);
  await page.getByLabel("New password").fill(who.password);
  await page.getByLabel("Repeat the password").fill(who.password);
  await page.getByRole("button", { name: "Save and sign in" }).click();
  await expect(page.getByRole("heading", { name: "My files" })).toBeVisible();
  return page;
}
