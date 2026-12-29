# Meta website

From the repository root, build both live demos and serve the static site.

```sh
./website/build.sh
python3 -m http.server 3000 --bind 127.0.0.1 --directory website
```

Open [03 Live Demo](http://127.0.0.1:3000/#demo) for Rasterizer. Scroll one
viewport or select [Streamark](http://127.0.0.1:3000/#streamark) in the pinned
header to switch demos. The arrows next to the filenames open the examples
on GitHub. Pause Streamark to scroll through earlier output, or use **Edit**
to replace the input and run it again.

The build compiles [Rasterizer.meta](../examples/rasterizer/meta/Rasterizer.meta)
and [Streamark.meta](../examples/streamark/meta/Streamark.meta) to JavaScript.
It copies the Canvas host, glyph license and shared Streamark player into
`website/generated/`. It also follows the example's symlink to the
[language tour](../docs/language-tour.md) so the deployed site can serve it
as a regular file. Rebuild after editing either example or the tour.
Generated files are ignored by Git.

The section header uses Pause, Play and RotateCcw from Lucide 1.17.0.
See [the Lucide license](lucide-LICENSE.txt).

## Vercel

Set the project's Root Directory to the repository root (`.`). The compiler,
standard library, examples and tour are all outside `website/`. The root
[`vercel.json`](../vercel.json) selects [the build script](vercel-build.sh),
which bootstraps Rust if Cargo is missing, runs the site build and stages
the static files in `website/dist/`. The build needs no Swift toolchain.

To inspect the deployment locally, run these commands from the repository root.

```sh
./website/vercel-build.sh
python3 -m http.server 3000 --bind 127.0.0.1 --directory website/dist
```

For Git deployments, import the repository with the settings above. For
manual deployments, [deploy.sh](deploy.sh) runs the Vercel CLI from the
repository root, using `npx` if the CLI is not installed. The
[first deployment of a new Vercel project](https://vercel.com/docs/cli/deploy#prod)
goes to production even without `--prod`. For an existing project with a
production deployment, use the following commands.

```sh
./website/deploy.sh          # Preview
./website/deploy.sh --prod   # Production
```
