// SPDX-License-Identifier: Apache-2.0
// Prepares the share extension of the iPhone app for a build for the App Store
// (ADR-0058, ADR-0064 rule 9). The Tauri CLI signs the app's target and sets its
// build number, but knows nothing of a second target. So this sets for it:
// - manual signing with the Apple Distribution certificate and its own profile,
//   in the Xcode project and in ExportOptions.plist (the CLI adds the app's);
// - the app's build number, which the App Store wants to be the same.
// Only the release job runs this; do not commit what it changes.
//
//   node scripts/ios-share-signing.mjs --profile <UUID> --build <number>
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const BUNDLE_ID = "cc.kraml.schnipsle.share";
const apple = (file) => fileURLToPath(new URL(`../src-tauri/gen/apple/${file}`, import.meta.url));

const arg = (name, pattern) => {
  const at = process.argv.indexOf(name);
  const value = at === -1 ? "" : (process.argv[at + 1] ?? "");
  if (!pattern.test(value)) {
    console.error("usage: node scripts/ios-share-signing.mjs --profile <UUID> --build <number>");
    process.exit(2);
  }
  return value;
};
const profile = arg("--profile", /^[0-9a-fA-F-]{36}$/);
const build = arg("--build", /^\d+(\.\d+)*$/);

const project = apple("schnipsle.xcodeproj/project.pbxproj");
let signed = 0;
const text = readFileSync(project, "utf8").replace(
  /^\t\t[0-9A-F]{24} \/\* release \*\/ = \{\n.*?^\t\t\};\n/gms,
  (block) => {
    if (!block.includes(`PRODUCT_BUNDLE_IDENTIFIER = ${BUNDLE_ID};`)) return block;
    signed += 1;
    return block
      .replace(/^\t+"?(CODE_SIGN_(IDENTITY|STYLE)|PROVISIONING_PROFILE_SPECIFIER)\b.*\n/gm, "")
      .replace(
        "buildSettings = {\n",
        "buildSettings = {\n" +
          '\t\t\t\tCODE_SIGN_IDENTITY = "Apple Distribution";\n' +
          "\t\t\t\tCODE_SIGN_STYLE = Manual;\n" +
          `\t\t\t\tPROVISIONING_PROFILE_SPECIFIER = "${profile}";\n`,
      );
  },
);
if (signed !== 1) {
  console.error(`${project}: ${String(signed)} release configurations of ${BUNDLE_ID}, not one`);
  process.exit(1);
}
writeFileSync(project, text);

const plistBuddy = (file, ...commands) =>
  execFileSync("/usr/libexec/PlistBuddy", [...commands.flatMap((c) => ["-c", c]), file]);
plistBuddy(
  apple("ExportOptions.plist"),
  "Add :provisioningProfiles dict",
  `Add :provisioningProfiles:${BUNDLE_ID} string ${profile}`,
);
plistBuddy(apple("SchnipsleShare/Info.plist"), `Set :CFBundleVersion ${build}`);
console.log(`The share extension is signed with profile ${profile} and has build number ${build}.`);
