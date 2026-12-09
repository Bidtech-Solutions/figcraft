// A forgotten password: the sign-in page's link sends a code by email (to the local stack's
// Mailpit), and the code with a new password signs the person straight in.
import { test, expect } from "@playwright/test";
import { ADMIN, run, signIn, addPerson, acceptInvite, context } from "./helpers";

const MAILPIT = "http://mailpit:8025";

test("a forgotten password is reset with a code from the email, and signs in", async ({ page, browser, request }) => {
  const di = { email: `di-${run}@example.com`, name: `Di ${run}`, password: "di's first long password" };
  await signIn(page, ADMIN.email, ADMIN.password);
  const invite = await addPerson(page, di);
  const own = await context(browser);
  await (await acceptInvite(own, invite, di)).close();
  await own.close();

  // Signed out, Di asks for a code from the sign-in page.
  const fresh = await context(browser);
  const p = await fresh.newPage();
  await p.goto("/login");
  await expect(p.getByRole("img", { name: "Bidtech" })).toBeVisible();
  await p.getByRole("link", { name: "Forgot your password?" }).click();
  await p.getByLabel("Email").fill(di.email);
  await p.getByRole("button", { name: "Send the code" }).click();
  await expect(p.getByRole("heading", { name: "Choose a new password" })).toBeVisible();

  let code = "";
  await expect
    .poll(async () => {
      const found = await (await request.get(`${MAILPIT}/api/v1/search?query=${encodeURIComponent(`to:${di.email}`)}`)).json();
      const id = found.messages?.find((m: any) => /code/i.test(m.Subject))?.ID;
      if (!id) return "";
      const full = await (await request.get(`${MAILPIT}/api/v1/message/${id}`)).json();
      code = /\b\d{6}\b/.exec(full.Text)?.[0] ?? "";
      return code;
    })
    .toMatch(/^\d{6}$/);

  const fresh_password = "di's second long password";
  await p.getByLabel("Code from the email").fill(code);
  await p.getByLabel("New password").fill(fresh_password);
  await p.getByLabel("Repeat the password").fill(fresh_password);
  await p.getByRole("button", { name: "Save and sign in" }).click();
  // Straight in, no second sign-in.
  await expect(p.getByRole("heading", { name: "My files" })).toBeVisible();
  await fresh.close();
});
