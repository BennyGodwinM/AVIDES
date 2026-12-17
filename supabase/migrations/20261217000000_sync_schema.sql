-- AVIDES cloud sync on Supabase (one project = one account, same protocol as acd-sync-server).
-- All access goes through the `sync` Edge Function with the service role; RLS is on and no policy
-- exists, so the public API keys can read and write nothing here.

create sequence if not exists public.sync_seq;

create table if not exists public.sync_items (
  id          text primary key check (id ~ '^[A-Za-z0-9_-]{1,64}$'),
  kind        text not null check (kind in ('project','preset','setting')),
  name        text not null check (length(btrim(name)) > 0 and length(name) <= 256),
  revision    bigint not null,
  hash        text not null,
  content     text not null default '',
  deleted     boolean not null default false,
  deleted_at  timestamptz,
  seq         bigint not null
);
create index if not exists sync_items_seq_idx on public.sync_items (seq);
alter table public.sync_items enable row level security;

create table if not exists public.sync_tokens (
  id         text primary key,
  label      text not null,
  sha256     text not null unique,
  created_at timestamptz not null default now()
);
alter table public.sync_tokens enable row level security;

-- Cap the content size (one project file is tens of KB); matches the reference server's 8 MB body cap.
alter table public.sync_items drop constraint if exists sync_items_content_size;
alter table public.sync_items add constraint sync_items_content_size check (length(content) <= 8388608);

create or replace function public.sync_meta(i public.sync_items) returns jsonb
language sql immutable set search_path = public as $$
  select jsonb_build_object('id', i.id, 'kind', i.kind, 'name', i.name,
                            'revision', i.revision, 'hash', i.hash, 'deleted', i.deleted)
$$;

-- Each function returns {status, body} so the Edge Function maps it to HTTP unchanged.
create or replace function public.sync_list(p_since bigint) returns jsonb
language sql security definer set search_path = public as $$
  select jsonb_build_object('status', 200, 'body', jsonb_build_object(
    'cursor', coalesce((select last_value from public.sync_seq where is_called), 0),
    'items', coalesce((select jsonb_agg(public.sync_meta(t) order by t.seq)
                       from public.sync_items t where t.seq > p_since), '[]'::jsonb)))
$$;

create or replace function public.sync_get(p_id text) returns jsonb
language plpgsql security definer set search_path = public as $$
declare r public.sync_items;
begin
  select * into r from public.sync_items where id = p_id;
  if not found then return jsonb_build_object('status', 404, 'body', jsonb_build_object('error','not found')); end if;
  return jsonb_build_object('status', 200, 'body',
    public.sync_meta(r) || jsonb_build_object('content', case when r.deleted then '' else r.content end));
end $$;

create or replace function public.sync_put(p_id text, p_kind text, p_name text, p_base bigint, p_content text) returns jsonb
language plpgsql security definer set search_path = public as $$
declare cur public.sync_items; rev bigint; h text; s bigint;
begin
  if p_id !~ '^[A-Za-z0-9_-]{1,64}$' or btrim(p_name) = '' or length(p_name) > 256 or p_name ~ '[[:cntrl:]]'
     or p_kind not in ('project','preset','setting') then
    return jsonb_build_object('status', 400, 'body', jsonb_build_object('error','bad id or name'));
  end if;
  select * into cur from public.sync_items where id = p_id for update;
  if not found then
    if p_base is not null then
      return jsonb_build_object('status', 404, 'body', jsonb_build_object('error','not found'));
    end if;
    rev := 1;
  elsif p_base is not null and cur.revision = p_base then
    rev := p_base + 1;
  else
    return jsonb_build_object('status', 409, 'body', public.sync_meta(cur));
  end if;
  h := encode(extensions.digest(convert_to(p_content, 'UTF8'), 'sha256'), 'hex');
  s := nextval('public.sync_seq');
  insert into public.sync_items(id, kind, name, revision, hash, content, deleted, deleted_at, seq)
  values (p_id, p_kind, p_name, rev, h, p_content, false, null, s)
  on conflict (id) do update set kind = excluded.kind, name = excluded.name, revision = excluded.revision,
    hash = excluded.hash, content = excluded.content, deleted = false, deleted_at = null, seq = excluded.seq
  returning * into cur;
  return jsonb_build_object('status', 200, 'body', public.sync_meta(cur));
end $$;

create or replace function public.sync_delete(p_id text, p_base bigint) returns jsonb
language plpgsql security definer set search_path = public as $$
declare cur public.sync_items;
begin
  select * into cur from public.sync_items where id = p_id for update;
  if not found then return jsonb_build_object('status', 404, 'body', jsonb_build_object('error','not found')); end if;
  if cur.deleted then return jsonb_build_object('status', 200, 'body', public.sync_meta(cur)); end if;
  if cur.revision <> p_base then return jsonb_build_object('status', 409, 'body', public.sync_meta(cur)); end if;
  update public.sync_items set revision = revision + 1, deleted = true, deleted_at = now(), content = '',
    hash = encode(extensions.digest(''::bytea, 'sha256'), 'hex'), seq = nextval('public.sync_seq')
  where id = p_id returning * into cur;
  return jsonb_build_object('status', 200, 'body', public.sync_meta(cur));
end $$;

-- Tombstones are kept 30 days (design note), then purged.
create or replace function public.sync_purge() returns integer
language sql security definer set search_path = public as $$
  with d as (delete from public.sync_items where deleted and deleted_at < now() - interval '30 days' returning 1)
  select count(*)::int from d
$$;

-- Token check by SHA-256 of the bearer token.
create or replace function public.sync_token_ok(p_token text) returns boolean
language sql security definer set search_path = public as $$
  select exists (select 1 from public.sync_tokens
                 where sha256 = encode(extensions.digest(convert_to(p_token, 'UTF8'), 'sha256'), 'hex'))
$$;

-- Nobody but the service role (the Edge Function) may call these.
revoke all on function public.sync_list(bigint), public.sync_get(text),
  public.sync_put(text,text,text,bigint,text), public.sync_delete(text,bigint),
  public.sync_purge(), public.sync_token_ok(text), public.sync_meta(public.sync_items)
  from public, anon, authenticated;
grant execute on function public.sync_list(bigint), public.sync_get(text),
  public.sync_put(text,text,text,bigint,text), public.sync_delete(text,bigint),
  public.sync_purge(), public.sync_token_ok(text), public.sync_meta(public.sync_items)
  to service_role;
revoke all on public.sync_items, public.sync_tokens from anon, authenticated;
