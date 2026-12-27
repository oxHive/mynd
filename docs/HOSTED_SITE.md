# The hosted site

`https://console.oxhive.dev` serves the hosted build of `dashboard/`: a sign-in page at `/` and a demo with sample data at `/demo/`. It is a Cloudflare Worker named `oxhive-console` that only serves static files (`dashboard/wrangler.jsonc`).

## How it is published

The `hosted-site` job in `.github/workflows/publish.yml` publishes it after each release, from the same tag. Release candidates (`-rc` tags) are skipped. The job then checks that the live site is exactly this build and sends the headers in `dashboard/public-hosted/_headers`.

Nothing else publishes the site. Pull requests only test it, on Cloudflare's local server.

## Set up once

1. Create the Worker. A token for a single Worker needs the Worker to exist. In `dashboard/`:

   ```sh
   bun install
   bunx wrangler login
   bun run build:hosted
   bunx wrangler deploy
   ```

   It has no public address yet.
2. In GitHub, set up two rules. Do this before the next release: GitHub creates a missing environment by itself, without the first rule.

   **Which refs can use the secrets.** In Settings > Environments, create `console`. Under Deployment branches and tags, choose Selected branches and tags, then add one rule with the ref type Tag and the name pattern `v*`. Add no other rule, not even for `main`.

   **Who can create those tags.** The first rule only checks the tag's name, so anyone who can push a `v*` tag can use the token. In Settings > Rules > Rulesets > New ruleset > New tag ruleset, set:

   | Setting | Value |
   |---|---|
   | Name | `release tags` |
   | Enforcement status | Active |
   | Bypass list | Repository admin, or the role that releases. Without it nobody can push a release tag. |
   | Target tags | Include by pattern: `v*` |
   | Rules | Restrict creations, Restrict updates, Restrict deletions |

3. In Cloudflare, create an account API token with the role Editor on the Worker `oxhive-console` only. In GitHub, under Settings > Environments > `console` > Environment secrets, add:

   | Name | Value |
   |---|---|
   | `CLOUDFLARE_API_TOKEN` | the token |
   | `CLOUDFLARE_ACCOUNT_ID` | the account ID, which `bunx wrangler whoami` shows |

   Add both as environment secrets, not variables: the workflow reads them from `secrets`. Don't add them as repository secrets, which every workflow can read.
4. Attach the address: Workers & Pages > `oxhive-console` > Settings > Domains & Routes > Add > Custom Domain > `console.oxhive.dev`. The site is public from then on.
5. Keep Cloudflare features that change pages, such as Web Analytics, off for this address. The live check fails if anything is added.

## Roll back

In Cloudflare, open Workers & Pages > `oxhive-console` > Deployments, find the version tagged with the release you want, and choose Rollback. The next release replaces it.

Cloudflare keeps the 100 newest versions. Older ones can be deleted after 30 days.

## When the job fails

The release itself is already out. Fix the cause, then re-run the failed job. If the job was skipped because part of the release failed, such as Homebrew, re-run the failed jobs: that runs this one too. Re-running the job of an older release publishes that older version.

To check the site by hand, build the tag that should be live, then run this in `dashboard/`:

```sh
node scripts/check-live.js https://console.oxhive.dev
```

## Changing a header

Edit `dashboard/public-hosted/_headers` and the headers test in `dashboard/e2e-hosted/demo.spec.js`.

Only `https://oxhive.dev` may show the site in a frame, and only `/demo/` and what is under it. `/demo/embed/` is made for that: only the Memories screen, in light, or in dark with `?theme=dark`. The frame needs `allow="clipboard-write"`, or the browser blocks its copy buttons.
