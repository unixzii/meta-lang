# Meta website

From the repository root, build the live demo and serve the static site.

```sh
./website/build.sh
python3 -m http.server 3000 --bind 127.0.0.1 --directory website
```

Open [03 Live Demo](http://127.0.0.1:3000/#demo). The build compiles
[Rasterizer.meta](../examples/rasterizer/meta/Rasterizer.meta) to JavaScript
and copies the shared Canvas host and glyph license into `website/generated/`.
Run it again after changing the example during local development.
The generated files are ignored by Git.

The section header uses Pause, Play and RotateCcw from Lucide 1.17.0.
See [the Lucide license](lucide-LICENSE.txt).

## Vercel

Set the project's Root Directory to the repository root (`.`). The compiler,
standard library and example are all outside `website/`. The root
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
