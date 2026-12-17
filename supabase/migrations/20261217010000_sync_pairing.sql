-- Device pairing: a paired device asks for a short-lived one-time code; a new device trades the code for
-- its own token. No SQL editor needed after the very first device (whose code the owner mints once).

create table if not exists public.sync_pairing (
  code_hash  text primary key,
  expires_at timestamptz not null,
  created_at timestamptz not null default now()
);
alter table public.sync_pairing enable row level security;
create table if not exists public.sync_pair_fail (at timestamptz not null default now());
alter table public.sync_pair_fail enable row level security;
revoke all on public.sync_pairing, public.sync_pair_fail from anon, authenticated;

-- 8 characters from a 31-letter alphabet without look-alikes (about 40 bits), shown as XXXX-XXXX.
create or replace function public.sync_pair_start(p_minutes int default 10) returns jsonb
language plpgsql security definer set search_path = public as $$
declare alphabet text := 'ABCDEFGHJKLMNPQRSTUVWXYZ23456789'; b bytea := extensions.gen_random_bytes(8); c text := ''; i int;
begin
  for i in 0..7 loop c := c || substr(alphabet, (get_byte(b, i) % 32) + 1, 1); end loop;
  delete from public.sync_pairing where expires_at < now();
  insert into public.sync_pairing(code_hash, expires_at)
  values (encode(extensions.digest(convert_to(c, 'UTF8'), 'sha256'), 'hex'), now() + make_interval(mins => least(greatest(p_minutes,1),1440)));
  return jsonb_build_object('status', 200, 'body',
    jsonb_build_object('code', substr(c,1,4) || '-' || substr(c,5,4), 'expires_in', least(greatest(p_minutes,1),1440) * 60));
end $$;

create or replace function public.sync_pair_claim(p_code text, p_label text) returns jsonb
language plpgsql security definer set search_path = public as $$
declare c text := upper(regexp_replace(coalesce(p_code,''), '[^A-Za-z0-9]', '', 'g')); h text; tok text; tid text; n int;
begin
  delete from public.sync_pair_fail where at < now() - interval '10 minutes';
  select count(*) into n from public.sync_pair_fail;
  if n >= 10 then
    return jsonb_build_object('status', 429, 'body', jsonb_build_object('error', 'too many wrong codes; wait ten minutes'));
  end if;
  h := encode(extensions.digest(convert_to(c, 'UTF8'), 'sha256'), 'hex');
  delete from public.sync_pairing where code_hash = h and expires_at > now();
  if not found then
    insert into public.sync_pair_fail default values;
    return jsonb_build_object('status', 403, 'body', jsonb_build_object('error', 'wrong or expired pairing code'));
  end if;
  tok := 'avs_' || encode(extensions.gen_random_bytes(32), 'hex');
  tid := substr(encode(extensions.digest(convert_to(tok, 'UTF8'), 'sha256'), 'hex'), 1, 8);
  insert into public.sync_tokens(id, label, sha256)
  values (tid, left(coalesce(nullif(btrim(p_label),''),'device'), 64), encode(extensions.digest(convert_to(tok, 'UTF8'), 'sha256'), 'hex'));
  return jsonb_build_object('status', 200, 'body', jsonb_build_object('token', tok, 'token_id', tid));
end $$;

revoke all on function public.sync_pair_start(int), public.sync_pair_claim(text,text) from public, anon, authenticated;
grant execute on function public.sync_pair_start(int), public.sync_pair_claim(text,text) to service_role;
