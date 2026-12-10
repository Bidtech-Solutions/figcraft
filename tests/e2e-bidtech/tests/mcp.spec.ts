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
    `<body style="margin:0;font-family:sans-serif">` +
      // First in the page but fixed over it; its colour in oklch, as Tailwind v4 writes them.
      `<nav style="position:fixed;top:0;left:0;right:0;height:48px;z-index:50;background:oklch(0.62 0.21 259.8)"></nav>` +
      `<header style="background:#1e40af;color:#fff;padding:24px;margin:64px 16px 16px;border-radius:12px;box-shadow:0 4px 6px rgba(0,0,0,.1)">` +
      `<h1 style="margin:0;font-size:32px">Imported ${run}</h1></header>` +
      `<section style="height:160px;margin:16px;background-image:linear-gradient(to right,#2563eb,#9333ea)">` +
      `<span style="font-size:28px;background-image:linear-gradient(90deg,#f59e0b,#ef4444);-webkit-background-clip:text;background-clip:text;color:transparent">Gradient ${run}</span></section>` +
      `<p style="margin:16px;padding:8px 0;border-bottom:1px solid lab(90 0 -5)">A paragraph under it 🙂</p>` +
      // Cards in a CSS grid, the middle row of buttons in a flex row.
      `<div aria-label="Cards" style="display:grid;grid-template-columns:repeat(3,1fr);gap:16px;padding:16px">` +
      `<div style="grid-column:span 2;height:80px;background:#e0e7ff"></div><div style="height:80px;background:#e0e7ff"></div>` +
      `<div style="height:60px;background:#e0e7ff"></div></div>` +
      `<div aria-label="Buttons" style="display:flex;gap:12px;padding:0 16px;align-items:center">` +
      `<button style="all:unset;padding:8px 16px;background:#1e40af;color:#fff">One</button>` +
      `<button style="all:unset;padding:8px 16px;background:#1e40af;color:#fff">Two</button></div>` +
      // An icon sized and coloured by CSS (currentColor), as icon sets draw them.
      `<p aria-label="Alert" style="margin:16px;color:#ef4444"><svg viewBox="0 0 24 24" style="width:16px;height:16px;display:block"><path fill="currentColor" d="M0 0h24v24H0z"/></svg></p>` +
      `<a aria-label="WhatsApp" href="#" style="position:fixed;right:16px;bottom:16px;width:56px;height:56px;border-radius:28px;background:#22c55e;z-index:60"></a>` +
      `</body>`,
  );
  const snapshot = await site.evaluate(script);
  await site.close();
  const imported = await tool(request, token, session, "import_dom", { snapshot, x: 400, y: 0 });
  expect(imported.layers).toBeGreaterThanOrEqual(5);
  expect(imported.width).toBeGreaterThanOrEqual(800);
  // The small floating button is left out, by name; the bar across the window stays.
  expect(imported.fixedLeftOut.layers).toEqual(["WhatsApp"]);
  expect(imported.leftOut).toBeUndefined();
  await expect.poll(async () => docText(editor)).toContain(`Imported ${run}`);
  const header = await tool(request, token, session, "find_nodes", { name: "Header" });
  const heading = await tool(request, token, session, "find_nodes", { text: `Imported ${run}` });
  const [hb, tb] = [header.layers[0].bounds, heading.layers[0].bounds];
  // The heading sits inside the header, as on the page.
  expect(tb.x).toBeGreaterThan(hb.x);
  expect(tb.y).toBeGreaterThan(hb.y);
  expect(tb.x + tb.width).toBeLessThan(hb.x + hb.width);
  const layer = async (find: object, fields: string[]) => {
    const found = await tool(request, token, session, "find_nodes", find);
    expect(found.layers.length, JSON.stringify(find)).toBeGreaterThan(0);
    return JSON.stringify(await tool(request, token, session, "get_node", { id: found.layers[0].id, fields })).toLowerCase();
  };
  // The fixed bar is a layer with its oklch colour, stacked over what came after it in the page.
  expect(await layer({ name: "Navigation" }, ["fills"])).not.toContain('"fills":[]');
  const frames = (await tool(request, token, session, "find_nodes", { type: "FRAME" })).layers.map((l: { name: string }) => l.name);
  expect(frames.indexOf("Navigation")).toBeGreaterThan(frames.indexOf("Header"));
  // Gradients: the section's background, and the text clipped to one.
  expect(await layer({ name: "Section" }, ["fills"])).toContain("linear");
  expect(await layer({ text: `Gradient ${run}` }, ["fills"])).toContain("linear");
  // The page's structure comes along: the grid as a grid, the flex row as auto layout.
  expect(imported.autoLayouts).toBeGreaterThanOrEqual(2);
  expect(await layer({ name: "Cards" }, ["layout"])).toContain('"grid"');
  expect(await layer({ name: "Buttons" }, ["layout"])).toContain('"horizontal"');
  // The icon comes in at its size on the page, in its colour.
  const everything = (await tool(request, token, session, "find_nodes", { limit: 2000 })).layers as { id: number; type: string; bounds: { width: number; height: number } }[];
  const small = everything.filter((v) => v.type !== "TEXT" && Math.abs(v.bounds.width - 16) < 1 && Math.abs(v.bounds.height - 16) < 1);
  expect(small.length).toBeGreaterThan(0);
  const fills = await Promise.all(small.map(async (v) => JSON.stringify(await tool(request, token, session, "get_node", { id: v.id, fields: ["fills"] })).toLowerCase()));
  expect(fills.some((f) => f.includes("ef4444") || f.includes("0.937"))).toBe(true);
  // The brand font in the image has its weights: ExtraBold sets wider than Regular.
  const regular = await tool(request, token, session, "measure_text", { text: "Bidtech heading", fontFamily: "Plus Jakarta Sans", fontSize: 32, fontWeight: 400 });
  const heavy = await tool(request, token, session, "measure_text", { text: "Bidtech heading", fontFamily: "Plus Jakarta Sans", fontSize: 32, fontWeight: 800 });
  expect(regular.fontFound).toBe(true);
  expect(heavy.width).toBeGreaterThan(regular.width);
  // A border on the bottom only stays there.
  expect(await layer({ name: "Paragraph" }, ["strokeSides"])).toMatch(/"strokesides":\[0,0,1,0\]/);

  // A second agent session of the same person, with a name of its own, works beside the first.
  const init2 = await rpc(request, token, null, {
    jsonrpc: "2.0",
    id: 1,
    method: "initialize",
    params: { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: AGENT, version: "1" } },
  });
  const second = init2.headers()["mcp-session-id"];
  await rpc(request, token, second, { jsonrpc: "2.0", method: "notifications/initialized" });
  await tool(request, token, second, "open_file", { file: fileId, as: "Builder-2" });
  await expect.poll(async () => JSON.stringify(await peers(editor))).toContain(`Builder-2 · ${AGENT} (${ADMIN.name})`);
  // It places an icon from the server's library (downloaded when the portal started) without
  // writing any SVG; the open editor shows it.
  await expect
    .poll(
      async () => {
        const r = await rpc(request, token, second, { jsonrpc: "2.0", id: 6, method: "tools/call", params: { name: "place_icon", arguments: { name: "bell", size: 32, x: 40, y: 140 } } });
        return (await answer(r)).result?.isError ? "not yet" : "placed";
      },
      { timeout: 90_000, intervals: [2_000] },
    )
    .toBe("placed");
  await expect.poll(async () => docText(editor)).toContain("bell");

  // Disconnecting the app: the agent leaves the file and its token stops working.
  await page.goto("/account/apps");
  await page.getByRole("button", { name: `Disconnect ${AGENT}` }).click();
  await expect.poll(async () => JSON.stringify(await peers(editor))).not.toContain(`${AGENT} (${ADMIN.name})`);
  expect((await rpc(request, token, session, { jsonrpc: "2.0", id: 5, method: "tools/list" })).status()).toBe(401);
  expect((await rpc(request, token, second, { jsonrpc: "2.0", id: 5, method: "tools/list" })).status()).toBe(401);
  expect(await docText(editor)).toContain(shapeName);
});
