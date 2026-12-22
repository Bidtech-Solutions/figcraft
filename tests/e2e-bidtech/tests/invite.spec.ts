// Sharing with someone who has no account invites them by email: the share page the editor's Share
// dialog shows adds them, and the invitation lands in the local stack's mail server (Mailpit).
import { test, expect } from "@playwright/test";
import { ADMIN, run, signIn, newDesign } from "./helpers";

const MAILPIT = "http://mailpit:8025";

test("inviting someone new sends them an email with the way in", async ({ page, request }) => {
  const fileName = `Invite board ${run}`;
  const guest = `guest-${run}@example.com`;
  await signIn(page, ADMIN.email, ADMIN.password);
  const fileUrl = await newDesign(page, fileName);
  const id = new URL(fileUrl, "https://figcraft.localhost").searchParams.get("file");

  // The page the editor's Share dialog shows: no sidebar, forms staying in it.
  await page.goto(`/file/${id}/share?embed=1`);
  await expect(page.locator("nav.side")).toHaveCount(0);
  await page.getByLabel("Add a person by email").fill(guest);
  await page.locator("#grant-role").selectOption("editor");
  await page.getByRole("button", { name: "Add", exact: true }).first().click();
  // The page has a second, screen-reader-only status for the copy buttons.
  await expect(page.getByRole("status").filter({ hasText: `Invited ${guest}` })).toBeVisible();
  expect(new URL(page.url()).search).toContain("embed=1");

  // The invitation arrived, naming the file, with a link to join that works.
  let message: any = null;
  await expect
    .poll(async () => {
      const found = await (await request.get(`${MAILPIT}/api/v1/search?query=${encodeURIComponent(`to:${guest}`)}`)).json();
      message = found.messages?.[0] ?? null;
      return message?.Subject ?? "";
    })
    .toContain(fileName);
  const full = await (await request.get(`${MAILPIT}/api/v1/message/${message.ID}`)).json();
  expect(full.HTML).toContain(fileName);
  const link = /https:\/\/figcraft\.localhost\/invite\/[A-Za-z0-9_-]+/.exec(full.Text)?.[0];
  expect(link).toBeTruthy();
  await page.context().clearCookies();
  const invite = await page.goto(new URL(link!).pathname);
  expect(invite?.status()).toBe(200);
  await expect(page.getByLabel("New password")).toBeVisible();
});
