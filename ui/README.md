# LiMa UI

React + TypeScript + Vite front end.

## Visual regression tests

`e2e/` holds Playwright screenshots of every route, diffed pixel by pixel
against the committed baselines. They run against mocked API data, so no Rust
server or library is needed.

```bash
pnpm test:visual                   # normal: Chromium, 1440 + 390 (runs in the Playwright image)
pnpm test:visual:update            # rewrite those baselines (review the PNG diffs!)
pnpm test:visual:release           # release: Chromium + Firefox, 390/768/1024/1440
pnpm test:visual:release:update    # rewrite the release baselines before tagging
pnpm test:visual:local             # fast loop on this host; may false-fail vs CI baselines
```

See [`e2e/README.md`](e2e/README.md).

## Design system

The visual tokens come from the Tolstoy design system
([`nax/design`](https://git.tolstoy.eu/nax/design)). `src/design-tokens.css` is
generated, not edited: after a design release, run

```bash
npm run sync:design -- ../../nax/design/css/tolstoy.css
```

from `ui/` (or set `DESIGN_CSS`). The generated file is committed so CI and
other checkouts do not need the design repo. `src/index.css` only adds the
Tailwind mappings and the LiMa-specific chart colours.

Theming uses `data-theme="light|dark"` on `<html>` (next-themes sets it), which
matches the design guide. Dialogs, menus and toasts use the design's single
`--shadow-overlay`; form controls and surfaces use the design radius scale.

---

This template provides a minimal setup to get React working in Vite with HMR and some ESLint rules.

Currently, two official plugins are available:

- [@vitejs/plugin-react](https://github.com/vitejs/vite-plugin-react/blob/main/packages/plugin-react) uses [Babel](https://babeljs.io/) (or [oxc](https://oxc.rs) when used in [rolldown-vite](https://vite.dev/guide/rolldown)) for Fast Refresh
- [@vitejs/plugin-react-swc](https://github.com/vitejs/vite-plugin-react/blob/main/packages/plugin-react-swc) uses [SWC](https://swc.rs/) for Fast Refresh

## React Compiler

The React Compiler is not enabled on this template because of its impact on dev & build performances. To add it, see [this documentation](https://react.dev/learn/react-compiler/installation).

## Expanding the ESLint configuration

If you are developing a production application, we recommend updating the configuration to enable type-aware lint rules:

```js
export default defineConfig([
  globalIgnores(['dist']),
  {
    files: ['**/*.{ts,tsx}'],
    extends: [
      // Other configs...

      // Remove tseslint.configs.recommended and replace with this
      tseslint.configs.recommendedTypeChecked,
      // Alternatively, use this for stricter rules
      tseslint.configs.strictTypeChecked,
      // Optionally, add this for stylistic rules
      tseslint.configs.stylisticTypeChecked,

      // Other configs...
    ],
    languageOptions: {
      parserOptions: {
        project: ['./tsconfig.node.json', './tsconfig.app.json'],
        tsconfigRootDir: import.meta.dirname,
      },
      // other options...
    },
  },
])
```

You can also install [eslint-plugin-react-x](https://github.com/Rel1cx/eslint-react/tree/main/packages/plugins/eslint-plugin-react-x) and [eslint-plugin-react-dom](https://github.com/Rel1cx/eslint-react/tree/main/packages/plugins/eslint-plugin-react-dom) for React-specific lint rules:

```js
// eslint.config.js
import reactX from 'eslint-plugin-react-x'
import reactDom from 'eslint-plugin-react-dom'

export default defineConfig([
  globalIgnores(['dist']),
  {
    files: ['**/*.{ts,tsx}'],
    extends: [
      // Other configs...
      // Enable lint rules for React
      reactX.configs['recommended-typescript'],
      // Enable lint rules for React DOM
      reactDom.configs.recommended,
    ],
    languageOptions: {
      parserOptions: {
        project: ['./tsconfig.node.json', './tsconfig.app.json'],
        tsconfigRootDir: import.meta.dirname,
      },
      // other options...
    },
  },
])
```
