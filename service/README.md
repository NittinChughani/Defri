# Defri online service

The production desktop uses https://defri-online.turnahead.workers.dev over HTTPS. The client accepts no custom URLs, follows no redirects, and stores the anonymous bearer token in memory. This is a public service with rate limiting. Session tokens provide no user identity or proof of an official client.

Deploy worker.mjs as an ES module with a Workers AI binding named AI and a SQLite-backed Durable Object binding named QUOTA for the exported Quota class. Create that class once with a new_sqlite_classes migration. The production Worker uses compatibility date 2025-11-01, disabled observability and no embedded service credentials. Keep request bodies and authorization headers out of logs. A different deployment requires updating ORIGIN in src-tauri/src/model.rs before rebuilding the desktop.

- GET /health checks the Worker version without invoking a model.
- POST /session issues a ten-minute session bound to a daily network address hash.
- POST /speech?lang=en accepts raw signed mono PCM at 16 kHz, little endian, 0.2–28 seconds. Other choices are ur and auto.
- POST /plan accepts a prompt, labels, nullable numbered choices and an optional base64 PNG. A planner can return only proposals. The desktop checks every ID against the current menu and requires review.
- No request accepts a model ID, executable, arbitrary inference configuration or remote image URL.

The coordinator enforces up to 24 inferences per minute and 400 per day per network address, 12 sessions per minute per address and 1,000 global sessions per UTC day. The shared daily limit is 7,000 estimated units. A speech turn costs rounded-up seconds plus three units. Text and vision are charged conservatively by input size plus an output allowance. This estimate is not a billing guarantee. Account-wide usage, provider pricing and request quotas are separate. Check Cloudflare usage before expanding access. No paid plan is required by this code.

Run node --test service/*.test.mjs with Node 24. Use generated audio and public test images for live checks. If the Worker is unavailable, the desktop must fail the turn without executing it or replaying it later.
