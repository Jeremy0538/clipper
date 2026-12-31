// Problem reports from Clipper: anyone may send one (a zip), only who has READ_KEY can read them.
// Kept 90 days in KV, then gone by themselves. The sender's IP address is not stored.
const MAX = 25 * 1024 * 1024; // the biggest value KV takes
const KEEP = 90 * 24 * 3600;

function mayRead(request, env) {
	const enc = new TextEncoder();
	const got = enc.encode(request.headers.get("authorization") || ""), want = enc.encode(`Bearer ${env.READ_KEY}`);
	return !!env.READ_KEY && got.byteLength === want.byteLength && crypto.subtle.timingSafeEqual(got, want);
}

const header = (request, name, max) => {
	try { return decodeURIComponent(request.headers.get(name) || "").slice(0, max); } catch { return ""; }
};

export default {
	async fetch(request, env) {
		const path = new URL(request.url).pathname, { method } = request;

		if (path === "/report" && method === "POST") {
			// shortcut: a limit per address only, so a determined sender can fill the free 1 GB; add a daily total if that happens
			const { success } = await env.LIMIT.limit({ key: request.headers.get("cf-connecting-ip") || "" });
			if (!success) return new Response("too many reports", { status: 429 });
			const size = Number(request.headers.get("content-length"));
			if (!size) return new Response("no report", { status: 411 });
			if (size > MAX) return new Response("too big", { status: 413 });
			const id = `${new Date().toISOString().slice(0, 19).replaceAll(":", "-")}-${crypto.randomUUID().slice(0, 8)}`;
			await env.REPORTS.put(id, request.body, {
				expirationTtl: KEEP,
				metadata: { version: header(request, "x-clipper-version", 40), text: header(request, "x-clipper-text", 200), size },
			});
			return Response.json({ id }, { status: 201 });
		}

		if (!mayRead(request, env)) return new Response("not found", { status: 404 });
		if (path === "/reports" && method === "GET") {
			const { keys } = await env.REPORTS.list(); // the first 1000
			return Response.json(keys.map((k) => ({ id: k.name, ...k.metadata })));
		}
		const id = /^\/report\/([\w-]+)$/.exec(path)?.[1];
		if (id && method === "GET") {
			const zip = await env.REPORTS.get(id, "stream");
			return zip ? new Response(zip, { headers: { "content-type": "application/zip" } }) : new Response("not found", { status: 404 });
		}
		if (id && method === "DELETE") {
			await env.REPORTS.delete(id);
			return new Response(null, { status: 204 });
		}
		return new Response("not found", { status: 404 });
	},
};
