// GitHub Pages serves docs/ directly, so check in this small, tree-shaken bundle.
import { build } from 'esbuild';

await build({
  stdin: {
    contents: "export { animate, inView, scroll } from 'framer-motion';",
    resolveDir: process.cwd(),
    sourcefile: 'landing-motion-entry.js',
    loader: 'js',
  },
  bundle: true,
  format: 'esm',
  platform: 'browser',
  target: ['es2020'],
  minify: true,
  legalComments: 'inline',
  outfile: 'docs/vendor/framer-motion.js',
});
