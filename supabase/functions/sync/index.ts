// AVIDES sync endpoint: the same /v1/items protocol as crates/acd-sync-server, backed by Postgres.
// Deploy with JWT verification off (auth is the device bearer token checked below).
// URL shape: https://<ref>.supabase.co/functions/v1/sync/v1/items
import { createClient } from "npm:@supabase/supabase-js@2";

const MAX_BODY = 8 * 1024 * 1024;
const db = createClient(Deno.env.get("SUPABASE_URL")!, Deno.env.get("SUPABASE_SERVICE_ROLE_KEY")!, {
  auth: { persistSession: false },
});

// CORS so the browser build (a different origin) can call this endpoint with fetch.
const cors = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Headers": "authorization, content-type",
  "Access-Control-Allow-Methods": "GET, PUT, POST, DELETE, OPTIONS",
  "Access-Control-Max-Age": "86400",
};
const json = (status: number, body: unknown) =>
  new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json", ...cors } });

async function rpc(fn: string, args: Record<string, unknown>) {
  const { data, error } = await db.rpc(fn, args);
  if (error) return json(500, { error: error.message });
  return json(data.status, data.body);
}

Deno.serve(async (req) => {
  if (req.method === "OPTIONS") return new Response(null, { status: 204, headers: cors });
  const pathname = new URL(req.url).pathname;
  // Pairing: claiming a code needs no token (the code is the credential: one-time, 10 minutes, rate limited).
  if (pathname.endsWith("/v1/pair/claim") && req.method === "POST") {
    let b: { code?: string; label?: string };
    try { b = await req.json(); } catch { return json(400, { error: "bad body" }); }
    return rpc("sync_pair_claim", { p_code: String(b.code ?? ""), p_label: String(b.label ?? "") });
  }
  const auth = req.headers.get("authorization") ?? "";
  const token = auth.startsWith("Bearer ") ? auth.slice(7).trim() : "";
  if (!token) return json(401, { error: "missing or unknown device token" });
  const ok = await db.rpc("sync_token_ok", { p_token: token });
  if (ok.error || ok.data !== true) return json(401, { error: "missing or unknown device token" });

  const url = new URL(req.url);
  const at = url.pathname.indexOf("/v1/");
  const path = at < 0 ? url.pathname : url.pathname.slice(at);
  const m = req.method;

  if (path === "/v1/items" && m === "GET") {
    const since = Number(url.searchParams.get("since") ?? "0");
    return rpc("sync_list", { p_since: Number.isFinite(since) ? since : 0 });
  }
  if (path.startsWith("/v1/items/")) {
    const id = decodeURIComponent(path.slice("/v1/items/".length));
    if (!/^[A-Za-z0-9_-]{1,64}$/.test(id)) return json(404, { error: "not found" });
    if (m === "GET") return rpc("sync_get", { p_id: id });
    if (m === "PUT") {
      const text = await req.text();
      if (text.length > MAX_BODY) return json(413, { error: "body too large" });
      let b: { kind?: string; name?: string; base_revision?: number | null; content?: string };
      try { b = JSON.parse(text); } catch (e) { return json(400, { error: `bad body: ${e}` }); }
      if (typeof b.kind !== "string" || typeof b.name !== "string" || typeof b.content !== "string") {
        return json(400, { error: "bad body: kind, name and content are required" });
      }
      return rpc("sync_put", {
        p_id: id, p_kind: b.kind, p_name: b.name, p_base: b.base_revision ?? null, p_content: b.content,
      });
    }
    if (m === "DELETE") {
      const base = url.searchParams.get("base_revision");
      if (base === null || !/^\d+$/.test(base)) return json(400, { error: "base_revision is required" });
      return rpc("sync_delete", { p_id: id, p_base: Number(base) });
    }
    return json(405, { error: "method not allowed" });
  }
  if (path === "/v1/pair/start" && m === "POST") return rpc("sync_pair_start", { p_minutes: 10 });
  if (path === "/v1/auth/device") return json(501, { error: "device sign-in is not implemented; ask the owner for a token" });
  return json(404, { error: "unknown path" });
});
