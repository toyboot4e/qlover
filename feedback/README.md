# feedback

The server that receives the feedback that users send from Qlover: a Cloudflare Worker that stores it in a D1 database. Nothing else can be reached through it, so it is read with the Cloudflare login of the maintainer.

```sh
just feedback             # prints the newest feedback
just feedback::dev        # serves the Worker on this computer
just feedback::check      # Biome and tsc
just feedback::test       # runs the tests in the runtime of Cloudflare
just feedback::deploy ID  # updates the table and the Worker
```

## Set up

This repository's database is already configured in `cloudflare.config.ts`. To set up a new deployment, the account should be on the Workers Free plan. Requests over its limits then fail, and cost nothing.

```sh
cd feedback
bun install
node_modules/.bin/cf auth login
node_modules/.bin/cf d1 create --name qlover-feedback
```

Put the `uuid` that this prints into `cloudflare.config.ts`, as the `id` of the database next to its `name`. Then run `just feedback::deploy` with it. The first time, it asks for the `workers.dev` subdomain of the account, which is `toyboot4e`. If the account has another one already, change it in the dashboard of Cloudflare, under Workers & Pages.

The URL is then `https://qlover-feedback.toyboot4e.workers.dev`. Neither the subdomain nor the name of the Worker can change later, as released versions of Qlover send to it. It is `SERVER` in [`feedback.rs`](../qlover-app/src/feedback.rs).

To try the page without sending there, run a debug build with `QLOVER_FAKE_FEEDBACK` set to the URL of another server, such as that of `just feedback::dev`.

## Requests

`POST /` takes JSON with `kind`, which is `bug` or `idea`, `message` and `name`. `email`, `version` and `doctor` are optional. It answers with a status and no body:

| Status | Meaning                                         |
|--------|-------------------------------------------------|
| `204`  | It is stored                                    |
| `400`  | It is not valid                                 |
| `404`  | The path is not `/`                             |
| `405`  | The method is not `POST`                        |
| `413`  | It is longer than 24 KiB                        |
| `415`  | `Content-Type` is not `application/json`        |
| `429`  | This IP address sent too much within a minute   |
| `503`  | 100 arrived within a day, and no more are taken |

The limit for an IP address is 3 a minute, which Cloudflare only counts roughly, so some more get through. What bounds a flood is the limit of a day.

## Privacy

The IP address is only used to limit the sender. It is neither stored nor logged by the Worker.

Treat what users write as untrusted, also when an AI reads it.
