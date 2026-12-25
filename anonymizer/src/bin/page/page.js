// Asks the server for Ironfly's result at each change, and for the tool's once the typing pauses.

const at = id => document.getElementById(id);
const texts = [at("rules"), at("input")];
let changes = 0; // An answer to an older text is dropped.
let pause;
let running = false; // One tool at a time, however fast someone types.

async function run(tool) {
  const answer = await fetch("/run", {
    method: "POST",
    body: JSON.stringify({ tool, rules: at("rules").value, input: at("input").value }),
  });
  if (!answer.ok) throw new Error(await answer.text());
  return answer.json();
}

function show(id, result) {
  const lines = result.lines
    ? result.lines.map(line => [line.text, line.differs ? "differs" : ""])
    : result.errors.map(error => [error, "error"]);
  at(id).replaceChildren(...lines.map(([text, kind]) => {
    const span = document.createElement("span");
    span.textContent = text; // Never as HTML: it comes from the input.
    span.className = kind;
    return span;
  }));
  at(id).classList.remove("old");
}

const time = ({ milliseconds: ms }) =>
  ms < 10 ? `${ms.toPrecision(2)} ms` : `${Math.round(ms).toLocaleString("en")} ms`;

function summary({ ironfly, tool, differences }) {
  if (ironfly.errors && tool.errors) return "Both give an error";
  if (ironfly.errors || tool.errors) return `Only ${ironfly.errors ? "Ironfly" : at("tool").value} gives an error`;
  if (differences === 0) return "Same result";
  return differences === 1 ? "1 difference" : `${differences} differences`;
}

async function changed() {
  const change = ++changes;
  const tool = at("tool").value;
  at("other").hidden = !tool;
  at("tool-name").textContent = tool;
  at("tool-result").classList.add("old");
  at("summary").textContent = tool ? "Comparing…" : "";
  clearTimeout(pause);
  if (tool) pause = setTimeout(compare, 400);
  try {
    const answer = await run("");
    if (change !== changes) return;
    show("ironfly", answer.ironfly);
    at("ironfly-time").textContent = time(answer.ironfly);
  } catch (error) {
    if (change === changes) at("summary").textContent = `No answer: ${error.message}`;
  }
}

async function compare() {
  if (running) {
    pause = setTimeout(compare, 100);
    return;
  }
  running = true;
  const change = changes;
  try {
    const answer = await run(at("tool").value);
    if (change !== changes) return;
    show("ironfly", answer.ironfly);
    show("tool-result", answer.tool);
    at("ironfly-time").textContent = time(answer.ironfly);
    at("tool-time").textContent = time(answer.tool);
    at("summary").textContent = summary(answer);
  } catch (error) {
    if (change === changes) at("summary").textContent = `No answer: ${error.message}`;
  } finally {
    running = false;
  }
}

// Hidden rules still apply.
function toggleRules() {
  const hidden = at("rules-column").toggleAttribute("hidden");
  at("toggle").textContent = hidden ? "Show rules" : "Hide rules";
  at("toggle").setAttribute("aria-expanded", !hidden);
}

async function start() {
  at("toggle").addEventListener("click", toggleRules);
  const names = await (await fetch("/tools")).json();
  at("tool").append(...names.map(name => new Option(name, name)));
  if (names.length) at("tool").value = names[0];
  texts.forEach(text => text.addEventListener("input", changed));
  at("tool").addEventListener("change", changed);
  changed();
}

start();
