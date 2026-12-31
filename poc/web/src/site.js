// What the pages share.
const at = id => document.getElementById(id);

// What Ironfly or another tool makes of `body`: `{ text }`, or `{ error }`, which is never empty.
async function ask(name, body) {
  const answer = await fetch(`/api/${name}`, { method: "POST", body });
  const text = await answer.text();
  return answer.ok ? { text: text.replace(/^\uFEFF/, "") } : { error: text || `failed with status ${answer.status}` };
}

// JSON.parse alone would make 75.5 of 75.50.
const parse = text => JSON.parse(text, (key, value, { source }) => typeof value === "number" ? JSON.rawJSON(source) : value);
