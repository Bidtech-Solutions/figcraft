// An agent connecting over MCP as Claude does, through the local Traefik: discovery, registration,
// sign-in and consent in the browser, PKCE, tokens and refresh; then its edits reach a person's open
// editor live, and disconnecting it on the Connected apps page stops it.
import { test, expect, type APIRequestContext, type APIResponse, type Page } from "@playwright/test";
import * as crypto from "node:crypto";
import { ADMIN, run, signIn, peers, openEditor, docText, newDesign } from "./helpers";

const SITE = "https://figcraft.localhost";
// A loopback callback, as Claude Code registers; nothing listens there, the test catches the redirect.
const CALLBACK = "http://127.0.0.1:33418/callback";
const AGENT = `Claude Code ${run}`;

const b64url = (b: Buffer) => b.toString("base64url");

async function rpc(request: APIRequestContext, token: string, session: string | null, body: object) {
  const headers: Record<string, string> = { authorization: `Bearer ${token}`, accept: "application/json, text/event-stream" };
  if (session) headers["mcp-session-id"] = session;
  return request.post("/mcp", { headers, data: body });
}

/** A JSON-RPC answer: plain JSON, or the one server-sent event a tool call is answered with. */
async function answer(r: APIResponse): Promise<any> {
  const text = await r.text();
  if (!(r.headers()["content-type"] ?? "").startsWith("text/event-stream")) return JSON.parse(text);
  const data = text.split(/\r?\n/).find((l) => l.startsWith("data:"));
  expect(data, text).toBeTruthy();
  return JSON.parse(data!.slice(5));
}

/** Call `name` with `args` and return its result, failing the test on a tool error. */
async function tool(request: APIRequestContext, token: string, session: string, name: string, args: object): Promise<any> {
  const r = await rpc(request, token, session, { jsonrpc: "2.0", id: 2, method: "tools/call", params: { name, arguments: args } });
  expect(r.status()).toBe(200);
  const body = await answer(r);
  expect(body.result?.isError, JSON.stringify(body)).toBeFalsy();
  const text = body.result.content[0].text;
  try {
    return JSON.parse(text);
  } catch {
    return text;
  }
}

/** Sign in on `page`, consent, and return the code the portal sends to the callback. */
async function authorize(page: Page, client: string, challenge: string, state: string): Promise<URL> {
  const q = new URLSearchParams({
    response_type: "code",
    client_id: client,
    redirect_uri: CALLBACK,
    code_challenge: challenge,
    code_challenge_method: "S256",
    state,
    resource: `${SITE}/mcp`,
    scope: "figcraft",
  });
  await page.goto(`/oauth/authorize?${q}`);
  await expect(page.getByRole("heading", { name: `Connect ${AGENT}?` })).toBeVisible();
  // The portal redirects to the callback; nothing answers there, so only the request is seen.
  const [callback] = await Promise.all([
    page.waitForRequest((r) => r.url().startsWith(CALLBACK)),
    page.getByRole("button", { name: "Connect", exact: true }).click(),
  ]);
  return new URL(callback.url());
}

test("an agent connects with OAuth, edits a file live, and stops when disconnected", async ({ page, request }) => {
  const fileName = `Agent board ${run}`;
  const shapeName = `Agent's card ${run}`;

  // Without a token /mcp says where to sign in.
  const bare = await request.post("/mcp", { data: { jsonrpc: "2.0", id: 1, method: "initialize", params: {} } });
  expect(bare.status()).toBe(401);
  const challengeHeader = bare.headers()["www-authenticate"] ?? "";
  const metadataUrl = /resource_metadata="([^"]+)"/.exec(challengeHeader)?.[1];
  expect(metadataUrl, challengeHeader).toBeTruthy();

  // Discovery, from the address the 401 gave.
  const prm = await (await request.get(new URL(metadataUrl!).pathname)).json();
  expect(prm.resource).toBe(`${SITE}/mcp`);
  const issuer = prm.authorization_servers[0];
  const asm = await (await request.get(`${new URL(issuer).pathname.replace(/\/$/, "")}/.well-known/oauth-authorization-server`)).json();
  expect(asm.code_challenge_methods_supported).toContain("S256");

  // Registration, as a public client.
  const reg = await request.post(new URL(asm.registration_endpoint).pathname, {
    data: { client_name: AGENT, redirect_uris: [CALLBACK], token_endpoint_auth_method: "none", grant_types: ["authorization_code", "refresh_token"], response_types: ["code"] },
  });
  expect(reg.status()).toBe(201);
  const client = (await reg.json()).client_id;

  // A file the administrator has open in the editor.
  await signIn(page, ADMIN.email, ADMIN.password);
  const fileId = new URL(await newDesign(page, fileName), "https://figcraft.localhost").searchParams.get("file")!;
  const editor = await page.context().newPage();
  await openEditor(editor, `/app/?file=${fileId}`);

  // Consent in the browser, then the code for tokens with the PKCE verifier.
  const verifier = b64url(crypto.randomBytes(32));
  const challenge = b64url(crypto.createHash("sha256").update(verifier).digest());
  const back = await authorize(page, client, challenge, `st-${run}`);
  expect(back.searchParams.get("state")).toBe(`st-${run}`);
  const code = back.searchParams.get("code")!;
  const tokenPath = new URL(asm.token_endpoint).pathname;
  const tokens = await (
    await request.post(tokenPath, { form: { grant_type: "authorization_code", code, client_id: client, redirect_uri: CALLBACK, code_verifier: verifier, resource: `${SITE}/mcp` } })
  ).json();
  expect(tokens.access_token, JSON.stringify(tokens)).toBeTruthy();
  // The code works once.
  const again = await request.post(tokenPath, { form: { grant_type: "authorization_code", code, client_id: client, redirect_uri: CALLBACK, code_verifier: verifier } });
  expect(again.status()).toBe(400);

  // Refreshing gives new tokens; the old refresh token is spent.
  const refreshed = await (await request.post(tokenPath, { form: { grant_type: "refresh_token", refresh_token: tokens.refresh_token, client_id: client } })).json();
  expect(refreshed.access_token).toBeTruthy();
  expect(refreshed.access_token).not.toBe(tokens.access_token);
  const stale = await request.post(tokenPath, { form: { grant_type: "refresh_token", refresh_token: tokens.refresh_token, client_id: client } });
  expect(stale.status()).toBe(400);
  const token = refreshed.access_token;

  // An MCP session: the portal's tools are there, file-path tools aren't.
  const init = await rpc(request, token, null, {
    jsonrpc: "2.0",
    id: 1,
    method: "initialize",
    params: { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: AGENT, version: "1" } },
  });
  expect(init.status()).toBe(200);
  const session = init.headers()["mcp-session-id"];
  expect(session).toBeTruthy();
  expect((await rpc(request, token, session, { jsonrpc: "2.0", method: "notifications/initialized" })).status()).toBe(202);
  const tools = (await (await rpc(request, token, session, { jsonrpc: "2.0", id: 3, method: "tools/list" })).json()).result.tools.map((t: any) => t.name);
  expect(tools).toEqual(expect.arrayContaining(["list_files", "open_file", "create_file", "run_command", "batch", "screenshot"]));
  expect(tools).not.toContain("save_file");

  // The agent finds the file, opens it, and its edit shows in the open editor.
  expect(JSON.stringify(await tool(request, token, session, "list_files", {}))).toContain(fileName);
  await tool(request, token, session, "open_file", { file: fileId });
  await expect.poll(async () => JSON.stringify(await peers(editor))).toContain(`${AGENT} (${ADMIN.name})`);
  const made = await tool(request, token, session, "run_command", { command: "shape.rectangle", params: { x: 40, y: 40, width: 120, height: 60 } });
  await tool(request, token, session, "run_command", { command: "node.set", params: { ids: [made.id], props: { name: shapeName } } });
  await expect.poll(async () => docText(editor)).toContain(shapeName);
  // A command outside the allowlist is refused, also inside a batch.
  const refused = await rpc(request, token, session, {
    jsonrpc: "2.0",
    id: 4,
    method: "tools/call",
    params: { name: "batch", arguments: { commands: [{ command: "collab.leave", params: {} }] } },
  });
  expect((await answer(refused)).result.isError).toBe(true);

  // A web page as layers: the agent's own browser takes the snapshot with the portal's script, and
  // the portal builds it in the file, where the open editor shows it.
  const { script } = await tool(request, token, session, "dom_snapshot_script", {});
  const site = await page.context().newPage();
  await site.setViewportSize({ width: 800, height: 600 });
  await site.setContent(
    `<body style="margin:0;font-family:sans-serif"><header style="background:#1e40af;color:#fff;padding:24px;margin:16px;border-radius:12px;box-shadow:0 4px 6px rgba(0,0,0,.1)">` +
      `<h1 style="margin:0;font-size:32px">Imported ${run}</h1></header><p style="margin:16px">A paragraph under it</p></body>`,
  );
  const snapshot = await site.evaluate(script);
  await site.close();
  const imported = await tool(request, token, session, "import_dom", { snapshot, x: 400, y: 0 });
  expect(imported.layers).toBeGreaterThanOrEqual(3);
  expect(imported.width).toBeGreaterThanOrEqual(800);
  await expect.poll(async () => docText(editor)).toContain(`Imported ${run}`);
  const header = await tool(request, token, session, "find_nodes", { name: "header" });
  const heading = await tool(request, token, session, "find_nodes", { text: `Imported ${run}` });
  const [hb, tb] = [header.layers[0].bounds, heading.layers[0].bounds];
  // The heading sits inside the header, as on the page.
  expect(tb.x).toBeGreaterThan(hb.x);
  expect(tb.y).toBeGreaterThan(hb.y);
  expect(tb.x + tb.width).toBeLessThan(hb.x + hb.width);

  // Disconnecting the app: the agent leaves the file and its token stops working.
  await page.goto("/account/apps");
  await page.getByRole("button", { name: `Disconnect ${AGENT}` }).click();
  await expect.poll(async () => JSON.stringify(await peers(editor))).not.toContain(`${AGENT} (${ADMIN.name})`);
  expect((await rpc(request, token, session, { jsonrpc: "2.0", id: 5, method: "tools/list" })).status()).toBe(401);
  expect(await docText(editor)).toContain(shapeName);
});
