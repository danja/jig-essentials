# jig-essentials
Essential plugins in Jig format.

- [Browse Jig Essentials](https://strandz.it/jig-essentials/) · [GitHub Pages](https://danja.github.io/jig-essentials/)
- [Open Jiggy](https://strandz.it/jiggy/) · [Source](https://github.com/danja/jiggy)
- [Read the Jig specification](https://strandz.it/jig-spec/) · [Source](https://github.com/danja/jig-spec)

## Publish the collection

Run `npm ci` in this checkout and in the adjacent `jig-spec` and `jiggy` checkouts.
The spec supplies the profile reader and shapes. Jiggy supplies catalogue, build and host tools during the migration. Build the plugins first, then run
`npm run site -- /tmp/release/jig-essentials` with an empty destination.
Run `node --test tests/site.test.js` to check the published index, profiles and manual links.

The site uses the public part of each plugin's `design.md` before Building notes,
or the profile's controls where there is no manual. Developer guides come from `docs/`.
Follow the [deployment runbook](https://github.com/danja/jiggy/blob/main/docs/deployment.md) to
publish the collection to strandz.it. The release workflow builds, validates and tests the collection
before publishing to GitHub Pages on a `v*` tag or a manual run.
