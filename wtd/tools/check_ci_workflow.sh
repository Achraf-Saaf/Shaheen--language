#!/usr/bin/env bash
set -euo pipefail

npx --yes js-yaml .github/workflows/shahin-ci.yml | node -e '
const data = JSON.parse(require("fs").readFileSync(0, "utf8"));
if (!data || typeof data !== "object" || !data.jobs || !data.jobs["compiler-quality"]) {
    console.error("workflow must define compiler-quality");
    process.exit(1);
}
console.log("workflow syntax ok");
'
