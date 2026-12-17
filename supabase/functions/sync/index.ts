// AVIDES sync endpoint: the same /v1/items protocol as crates/acd-sync-server, backed by Postgres.
// Deploy with JWT verification off (auth is the device bearer token checked below).
// URL shape: https://<ref>.supabase.co/functions/v1/sync/v1/items
import { createClient } from "npm:@supabase/supabase-js@2";

const MAX_BODY = 8 * 1024 * 1024;
const db = createClient(Deno.env.get("SUPABASE_URL")!, Deno.env.get("SUPABASE_SERVICE_ROLE_KEY")!, {
  auth: { persistSession: false },
});

const json = (status: number, body: unknown) =>
  new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });

async function rpc(fn: string, args: Record<string, unknown>) {
  const { data, error } = await db.rpc(fn, args);
  if (error) return json(500, { error: error.message });
  return json(data.status, data.body);
}

Deno.serve(async (req) => {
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
  if (path === "/v1/auth/device") return json(501, { error: "device sign-in is not implemented; ask the owner for a token" });
  return json(404, { error: "unknown path" });
});
