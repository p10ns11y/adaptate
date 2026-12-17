import { cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

let siteDirectory = fileURLToPath(new URL("..", import.meta.url));
let vercelConfig = JSON.parse(readFileSync(join(siteDirectory, "vercel.json"), "utf8"));

function assertPrebuilt(outputDirectory) {
  let configPath = join(outputDirectory, "config.json");
  let migrationPage = join(outputDirectory, "static", "docs", "migration-4-0");
  if (!existsSync(configPath)) throw new Error(`prebuilt output is missing config.json in ${outputDirectory}`);
  if (!existsSync(migrationPage)) throw new Error(`prebuilt output is missing docs/migration-4-0 in ${outputDirectory}`);
  let config = JSON.parse(readFileSync(configPath, "utf8"));
  let routes = Array.isArray(config.routes) ? config.routes : [];
  let headerRoute = routes.find((route) => {
    let headers = route.headers ?? {};
    return headers["Cross-Origin-Opener-Policy"] === "same-origin"
      && headers["Cross-Origin-Embedder-Policy"] === "require-corp"
      && headers["Cross-Origin-Resource-Policy"] === "same-origin";
  });
  if (!headerRoute) throw new Error("prebuilt output is missing COOP, COEP, or CORP");
  if (vercelConfig.trailingSlash !== true) throw new Error("vercel.json trailingSlash is not true");
  let trailingSlashRoute = routes.find((route) => route.status === 308 && route.headers?.Location === "/$1/");
  if (!trailingSlashRoute) throw new Error("prebuilt output is missing the trailingSlash redirect");
  let migrationRedirect = routes.find((route) => route.headers?.Location === "/docs/migration-2-4/");
  if (!migrationRedirect) throw new Error("prebuilt output is missing the migration redirect");
  let filesystemHandle = routes.find((route) => route.handle === "filesystem");
  if (!filesystemHandle) throw new Error("prebuilt output is missing the filesystem handle");
}

let projectFile = process.env.PREBUILT_PROJECT_FILE;
if (projectFile) {
  let project = JSON.parse(readFileSync(projectFile, "utf8"));
  let settings = project.settings ?? {};
  let rootDirectory = settings.rootDirectory ?? "";
  if (rootDirectory === ".") rootDirectory = "";
  settings.installCommand = "echo skip";
  settings.buildCommand = "echo site already built";
  settings.outputDirectory = rootDirectory ? "dist" : "apps/site/dist";
  project.settings = settings;
  writeFileSync(projectFile, `${JSON.stringify(project, null, 2)}\n`);
  let expected = rootDirectory ? `${rootDirectory}/.vercel/output` : ".vercel/output";
  process.stdout.write(`${expected}\n`);
} else if (process.env.PREBUILT_OUTPUT_DIR) {
  assertPrebuilt(process.env.PREBUILT_OUTPUT_DIR);
} else {
  let routingModule = process.env.ROUTING_UTILS_MODULE;
  if (!routingModule) throw new Error("ROUTING_UTILS_MODULE is not set");
  let routingUtils = await import(pathToFileURL(routingModule).href);
  let getTransformedRoutes = routingUtils.getTransformedRoutes ?? routingUtils.default?.getTransformedRoutes;
  if (typeof getTransformedRoutes !== "function") throw new Error("getTransformedRoutes is not exported");
  let transformed = getTransformedRoutes(vercelConfig);
  if (transformed.error) {
    let message = typeof transformed.error === "string" ? transformed.error : transformed.error.message;
    throw new Error(message ?? "Could not transform vercel.json");
  }
  let outputDirectory = join(siteDirectory, ".vercel", "output");
  let staticDirectory = join(outputDirectory, "static");
  rmSync(outputDirectory, { recursive: true, force: true });
  mkdirSync(staticDirectory, { recursive: true });
  cpSync(join(siteDirectory, "dist"), staticDirectory, { recursive: true });
  let config = {
    version: 3,
    routes: [...transformed.routes, { handle: "filesystem" }],
  };
  writeFileSync(join(outputDirectory, "config.json"), `${JSON.stringify(config, null, 2)}\n`);
  assertPrebuilt(outputDirectory);
}
