# Problem reports

The Cloudflare Worker behind Settings → Help → "Report a problem": Clipper sends one zip (text, status, logs,
pictures), KV keeps it for 90 days. Free plan, no card. Reading needs `READ_KEY`; agents read with `scripts/mcp/clipper_mcp.py`.

```sh
cd server/reports
npx wrangler deploy            # makes the KV namespace the first time
umask 077; mkdir -p ~/.config/clipper; openssl rand -hex 32 | tr -d '\n' > ~/.config/clipper/reports-key
npx wrangler secret put READ_KEY < ~/.config/clipper/reports-key
```

The address is in `src-tauri/src/report.rs` (`SERVER`). Released versions keep using it: it must stay.

Test (the Worker with a made-up KV, and the agent's side of it): `node server/reports/test.mjs`.
