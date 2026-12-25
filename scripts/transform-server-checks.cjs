#!/usr/bin/env node
// Regenerates assets/html-checks/server-checks.bundle.js from the upstream
// smtp4dev HtmlChecks bundle.
//
// Why: html-validate registers rule listeners with arrow functions that contain
// nested arrow functions. Boa 0.22 loses the lexical `this` binding of nested
// arrows created inside class methods, so rules such as attribute-boolean-style
// and element-permitted-content receive the global object as `this`.
// @babel/plugin-transform-arrow-functions rewrites arrows to plain functions
// with explicit `_this` captures, which Boa executes correctly. Arrows that use
// `super()` are left untouched (Babel cannot transform them without also
// transforming classes, and they are not affected by the nested-arrow bug).
//
// Usage:
//   npm install --no-save @babel/core @babel/plugin-transform-arrow-functions
//   node scripts/transform-server-checks.cjs <upstream-bundle.js> assets/html-checks/server-checks.bundle.js
const babel = require('@babel/core');
const fs = require('fs');

const skipSuperArrows = () => ({
  name: 'transform-arrow-functions-except-super',
  visitor: {
    ArrowFunctionExpression(path) {
      if (!path.isArrowFunctionExpression()) return;
      let hasSuper = false;
      path.traverse({
        Super(p) { hasSuper = true; p.stop(); },
        Function(p) { if (p.node !== path.node) p.skip(); },
      });
      if (hasSuper) return;
      path.arrowFunctionToExpression({ allowInsertArrow: false, noNewArrows: true });
    },
  },
});

const input = process.argv[2];
const output = process.argv[3];
if (!input || !output) {
  console.error('usage: node scripts/transform-server-checks.cjs <input.js> <output.js>');
  process.exit(2);
}
const src = fs.readFileSync(input, 'utf8');
const out = babel.transformSync(src, {
  configFile: false,
  babelrc: false,
  compact: false,
  comments: true,
  plugins: [skipSuperArrows],
  sourceType: 'script',
});
fs.writeFileSync(output, out.code, 'utf8');
console.log(`transformed ${src.length} -> ${out.code.length} bytes`);
