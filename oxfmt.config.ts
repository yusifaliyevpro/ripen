import { defineConfig } from "oxfmt";

export default defineConfig({
  printWidth: 120,
  singleQuote: false,
  insertFinalNewline: true,
  ignorePatterns: ["rust/target", "rust/tests/fixtures"],
  sortImports: {
    newlinesBetween: false,
  },
});
