# jig-essentials
Essential plugins in Jig format

## Publish the collection

Run `npm ci` in this checkout and in the adjacent `jig-spec` and `jiggy` checkouts.
The spec supplies the profile reader and shapes. Jiggy supplies catalogue, build and host tools during the migration. Build the plugins first, then run
`npm run site -- /tmp/release/jig-essentials` with an empty destination.
Run `node --test tests/site.test.js` to check the published index, profiles and manual links.

The site uses the public part of each plugin's `design.md` before Building notes,
or the profile's controls where there is no manual. Developer guides come from `docs/`.
Publish the generated directory together with the files in `deploy/`. On hyperdata run
`sudo bash install-essentials.sh` from the directory containing all three.
The site lives at [Jig Essentials](https://strandz.it/jig-essentials/), with a GitHub Pages
mirror at [danja.github.io/jig-essentials](https://danja.github.io/jig-essentials/). On `v*`
tags, `.github/workflows/release.yml` repeats the build, validation and tests, then publishes
the mirror. Jiggy checks the published index for changed profile digests. A source change
reaches users once the plugin is rebuilt and the new site published.
