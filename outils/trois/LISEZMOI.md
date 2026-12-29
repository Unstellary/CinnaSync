# Refaire web/three.js

Dans un dossier temporaire, avec `entree.js` à côté :

```
npm i three@0.188.0 esbuild
npx esbuild entree.js --bundle --format=esm --minify --legal-comments=inline --outfile=three.js
```
