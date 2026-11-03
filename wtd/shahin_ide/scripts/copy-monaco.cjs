const fs = require("node:fs");
const path = require("node:path");

const projectRoot = path.resolve(__dirname, "..");
const source = path.join(projectRoot, "node_modules", "monaco-editor", "min", "vs");
const destination = path.join(projectRoot, "public", "vs");

if (!fs.existsSync(path.join(source, "loader.js"))) {
  throw new Error("Monaco AMD loader was not found in node_modules.");
}

fs.rmSync(destination, { recursive: true, force: true });
fs.mkdirSync(path.dirname(destination), { recursive: true });
fs.cpSync(source, destination, { recursive: true });

console.log("Copied Monaco runtime to public/vs for offline use.");
