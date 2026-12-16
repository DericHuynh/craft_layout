// Checks a SARIF 2.1.0 log the accessibility audit wrote (a11y_audit.rs):
// it parses, and each result has what GitHub code scanning requires (a rule
// that the driver lists, a message, a location with an artifact URI and a
// start line, a fingerprint).
import { readFileSync } from 'node:fs';

const log = JSON.parse(readFileSync(process.argv[2], 'utf8'));
const fail = (why) => { console.error(why); process.exit(1); };
if (log.version !== '2.1.0' || !Array.isArray(log.runs) || log.runs.length !== 1) fail('not one SARIF 2.1.0 run');
const run = log.runs[0];
const rules = run.tool?.driver?.rules ?? [];
if (!run.tool.driver.name) fail('the driver has no name');
const ids = new Set();
for (const rule of rules) {
  if (!rule.id || ids.has(rule.id)) fail(`rule id missing or repeated: ${rule.id}`);
  ids.add(rule.id);
  if (!rule.shortDescription?.text || !rule.helpUri || !Array.isArray(rule.properties?.tags)) fail(`rule ${rule.id} is incomplete`);
}
if (!run.results.length) fail('no results');
for (const r of run.results) {
  if (rules[r.ruleIndex]?.id !== r.ruleId) fail(`ruleIndex ${r.ruleIndex} is not ${r.ruleId}`);
  if (!['error', 'warning', 'note', 'none'].includes(r.level)) fail(`level ${r.level}`);
  if (!r.message?.text) fail('a result has no message');
  const at = r.locations?.[0]?.physicalLocation;
  if (!at?.artifactLocation?.uri || !(at.region?.startLine >= 1)) fail('a result has no artifact and line');
  if (!r.locations[0].logicalLocations?.[0]?.fullyQualifiedName) fail('a result names no element');
  if (!Object.values(r.partialFingerprints ?? {}).every((v) => typeof v === 'string') || !Object.keys(r.partialFingerprints ?? {}).length) fail('a result has no fingerprint');
}
console.log(`${run.results.length} results, ${rules.length} rules`);
