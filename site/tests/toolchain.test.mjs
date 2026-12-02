import { test } from "node:test";
import assert from "node:assert/strict";
import { copyFile, mkdir, mkdtemp, readFile, rm, symlink, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { resolve } from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const site = fileURLToPath(new URL("../", import.meta.url));

test(
  "cached Astro builds preserve telemetry opt-outs without hashing them",
  { timeout: 30000 },
  async (t) => {
    const fixture = await mkdtemp(resolve(tmpdir(), "astro-toolchain-"));
    t.after(() => rm(fixture, { recursive: true, force: true }));
    for (const file of ["package.json", "package-lock.json", "vite.config.ts"]) {
      await copyFile(resolve(site, file), resolve(fixture, file));
    }
    await symlink(
      resolve(site, "node_modules"),
      resolve(fixture, "node_modules"),
      process.platform === "win32" ? "junction" : "dir",
    );
    await mkdir(resolve(fixture, "src/pages"), { recursive: true });
    await writeFile(resolve(fixture, "src/pages/index.astro"), "<p>Portable Astro build</p>\n");
    await writeFile(
      resolve(fixture, "astro.config.mjs"),
      `
    import { defineConfig } from "astro/config";
    if (process.env.ASTRO_TELEMETRY_DISABLED !== "1" || process.env.TELEMETRY_DISABLED !== "1") {
      throw new Error("Telemetry opt-out was not passed to Astro");
    }
    export default defineConfig({});
  `,
    );
    const env = { ...process.env, ASTRO_TELEMETRY_DISABLED: "1", TELEMETRY_DISABLED: "1" };
    const build = (variables) => {
      const result = spawnSync(resolve(site, "node_modules/.bin/vp"), ["run", "bundle"], {
        cwd: fixture,
        env: variables,
        encoding: "utf8",
      });
      const output = (result.stdout ?? "") + (result.stderr ?? "");
      assert.equal(result.status, 0, output);
      return output;
    };
    build(env);
    assert.match(
      await readFile(resolve(fixture, "dist/index.html"), "utf8"),
      /Portable Astro build/,
    );
    delete env.ASTRO_TELEMETRY_DISABLED;
    assert.match(build(env), /cache hit/);
  },
);
