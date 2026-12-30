#!/usr/bin/env dotnet
// Tests the design and behaviour of the pages of the proofs of concept in a browser: `dotnet run poc/web/tests/pages.cs`.
// Each line below with an id, such as `A5`, pins what a page does or looks like. Ask before you change, add or remove one.
// Ironfly's answers are real. Those of the other tool are made up here, so neither Java nor Microsoft's tool is needed.
// Downloads a browser the first time. Names after `--` run only those: `-- A5 V2`.
// `cargo test` checks how the servers protect the input.

#:include ../../../tests/check.cs
#:property PublishAot=false
#:package Microsoft.Playwright@1.66.1

using System.Collections.Concurrent;
using System.Diagnostics;
using System.Text.Json;
using System.Text.RegularExpressions;
using Microsoft.Playwright;
using static Microsoft.Playwright.Assertions;

const string Anonymizer = "anonymizer", Validator = "validator", Ironfly = "ironfly";

// The colors, in light and dark.
var colors = new Dictionary<string, (string Light, string Dark)>
{
    ["error"] = ("#a3161c", "#ff9a94"),
    ["error line"] = ("#fbdcda", "#552324"),
    ["warning"] = ("#7a5000", "#ecc46c"),
    ["warning line"] = ("#fff0c4", "#463812"),
    ["information"] = ("#5c5c5c", "#a8a8a8"),
    ["differs"] = ("#ffe2a8", "#5c4310"),
};
const string None = "rgba(0, 0, 0, 0)";

// A rule that changes nothing in these inputs, and an input for each page.
const string Keep = """{"fhirPathRules":[{"path":"Patient.name","method":"keep"}]}""";
const string Patient = """{"resourceType":"Patient","active":true,"birthDate":"1974-12-25","gender":"male"}""";
// As poc/validator/README.md says: the warning dom-6 in line 1, and the error pat-1 in line 2.
const string Contact = "{ \"resourceType\": \"Patient\", \"active\": true,\n  \"contact\": [{ \"gender\": \"female\" }]\n}";
const string R4 = "http://hl7.org/fhir/StructureDefinition/";
var pat1 = Issue("error", R4 + "Patient#pat-1", "Patient.contact[0]", 2);
var dom6 = Issue("warning", R4 + "DomainResource#dom-6", "Patient", 1);

if (Microsoft.Playwright.Program.Main(["install", "chromium", "--only-shell"]) != 0) return 1;
using var servers = Servers.Start();
if (servers is null) return 1;
using var playwright = await Playwright.CreateAsync();
await using var browser = await playwright.Chromium.LaunchAsync();
SetDefaultExpectTimeout(Tab.Patience);

(string Id, string What, Func<Task> Test)[] tests =
[
    // Both pages.
    ("B1", "The example is checked as soon as the page opens", async () =>
    {
        foreach (var name in new[] { Anonymizer, Validator })
        {
            var tab = await Open(name);
            var example = await tab.Input.InputValueAsync();
            await Until(() => tab.Asked.Contains((Ironfly, example)) && tab.Asked.Contains((tab.Other, example)));
            await Expect(tab.At("#ironfly")).ToContainTextAsync(name == Anonymizer ? "\"hidden\"" : "per-1");
        }
    }),
    ("B2", "Ironfly runs after each change, without a button", async () =>
    {
        foreach (var name in new[] { Anonymizer, Validator })
        {
            var tab = await Open(name);
            foreach (var word in new[] { "one", "two" })
            {
                await tab.Input.FillAsync($$"""{"resourceType":"Patient","{{word}}":1}""");
                await Expect(tab.At("#ironfly")).ToContainTextAsync($"Patient.{word}");
            }
            await Expect(tab.At("button:not(li button), input")).ToHaveCountAsync(0);
        }
        var rules = await Open(Anonymizer);
        await rules.At("#rules").FillAsync("{}");
        await Expect(rules.At("#ironfly")).ToContainTextAsync("no fhirPathRules");
    }),
    ("B3", "An answer to an older text that arrives late is dropped", async () =>
    {
        const string Old = """{"resourceType":"Patient","old":1}""", New = """{"resourceType":"Patient","new":1}""";
        foreach (var name in new[] { Anonymizer, Validator })
        {
            var tab = await Open(name, input => (422, input));
            var (ours, theirs) = (tab.Hold(Ironfly, Old), tab.Hold(tab.Other, New));
            await tab.Input.FillAsync(Old);
            await Until(() => tab.Asked.Contains((Ironfly, Old)));
            await tab.Input.FillAsync(New);
            await Expect(tab.At("#ironfly")).ToContainTextAsync("Patient.new");
            ours.SetResult();
            await tab.Answered(Ironfly, Old);
            await Expect(tab.At("#ironfly")).ToContainTextAsync("Patient.new");

            await Until(() => tab.Asked.Contains((tab.Other, New)));
            await tab.Input.FillAsync(Old);
            theirs.SetResult();
            await tab.Answered(tab.Other, New);
            await Expect(tab.At("#other")).Not.ToContainTextAsync("new", new() { Timeout = 1 });
            await Expect(tab.At("#other")).ToContainTextAsync("old");
        }
    }),
    ("B4", "Text from the input or a tool is shown as text, never as HTML", async () =>
    {
        const string Html = "<img src=x>";
        var tab = await Open(Anonymizer, input => (200, input));
        await tab.At("#rules").FillAsync(Keep);
        await tab.Input.FillAsync($$"""{"resourceType":"Patient","language":"{{Html}}"}""");
        await Shows();
        tab = await Open(Validator, _ => (200, Outcome(Issue("error", Html, "Patient" + Html, 1, Html))));
        await tab.Input.FillAsync($$"""{"resourceType":"Patient","{{Html}}":1}""");
        await Shows();
        foreach (var name in new[] { Anonymizer, Validator })
        {
            tab = await Open(name, _ => (422, Html));
            await Expect(tab.At("#other")).ToHaveTextAsync(Html);
            await Expect(tab.At("img")).ToHaveCountAsync(0);
        }

        async Task Shows()
        {
            await Expect(tab.At("#other")).ToContainTextAsync(Html);
            await Expect(tab.At("#ironfly")).ToContainTextAsync(Html);
            await Expect(tab.At("img")).ToHaveCountAsync(0);
        }
    }),
    ("B5", "What a tool says is wrong is shown in its place, in red, and wraps. The other tool still works", async () =>
    {
        var tab = await Open(Anonymizer, _ => (422, "it broke"));
        await Expect(tab.At("#other")).ToHaveTextAsync("it broke");
        await Color(tab, "#other", "color", "error");
        await Expect(tab.At("#ironfly")).ToContainTextAsync("\"hidden\"");
        tab = await Open(Anonymizer, _ => (200, Patient));
        await tab.Input.FillAsync("""{"resourceType":"Patient","active":1}""");
        await Expect(tab.At("#ironfly")).ToContainTextAsync("INVALID_TYPE Patient.active");
        await Color(tab, "#ironfly", "color", "error");
        await Expect(tab.At("#other")).ToContainTextAsync("1974-12-25");
        tab = await Open(Validator, _ => (422, "it broke"));
        await Expect(tab.At("#other")).ToHaveTextAsync("it broke");
        await Color(tab, "#other pre", "color", "error");
        await Expect(tab.At("#ironfly")).ToContainTextAsync("per-1");
        foreach (var name in new[] { Anonymizer, Validator })
        {
            tab = await Open(name, _ => (422, string.Concat(Enumerable.Repeat("it broke ", 100))));
            await Expect(tab.At("#other")).ToContainTextAsync("it broke");
            True(await tab.At("#other").EvaluateAsync<bool>("e => e.scrollWidth <= e.clientWidth"), "the error to wrap");
        }
    }),
    ("B6", "Light and dark follow the system", async () =>
    {
        foreach (var name in new[] { Anonymizer, Validator })
            foreach (var (dark, text) in new[] { (false, "rgb(0, 0, 0)"), (true, "rgb(255, 255, 255)") })
            {
                var tab = await Open(name, dark: dark);
                // Nothing covers the system's background.
                foreach (var part in new[] { "html", "body", "#input", "#ironfly", "#other" })
                    Equal($"{part} {text}; {None}", $"{part} {await tab.Css(part, "color", "background-color")}");
            }
    }),
    ("B7", "Long texts and lists scroll in their own box, never the page", async () =>
    {
        var many = string.Join(",", Enumerable.Repeat("""{"gender":"female"}""", 100));
        var input = $$"""{"resourceType":"Patient","language":"{{new string('a', 500)}}","contact":[{{many}}]}""";
        foreach (var name in new[] { Anonymizer, Validator })
        {
            var tab = await Open(name, _ => (200, name == Anonymizer ? input : Outcome([.. Enumerable.Repeat(pat1, 100)])));
            if (name == Anonymizer) await tab.At("#rules").FillAsync(Keep + new string('\n', 100));
            await tab.Input.FillAsync(input + new string('\n', 100));
            await Expect(tab.At(name == Anonymizer ? "#summary" : "#other-summary")).ToContainTextAsync(name == Anonymizer ? new Regex("^0 differing") : new Regex(@"· 0 only here"));
            foreach (var box in name == Anonymizer ? new[] { "#rules", "#input", "#ironfly", "#other" } : ["#input", "#ironfly", "#other"])
                True(await tab.At(box).EvaluateAsync<bool>("e => getComputedStyle(e).overflowY === 'auto' && e.scrollHeight > e.clientHeight"), $"{box} to scroll");
            True(await tab.Page.EvaluateAsync<bool>("(({ scrollHeight, scrollWidth }) => scrollHeight <= innerHeight && scrollWidth <= innerWidth)(document.documentElement)"),
                $"the {name} not to scroll");
        }
    }),
    ("B8", "The keyboard reaches the rules, texts, results and issues, and shows where it is", async () =>
    {
        foreach (var (name, stops) in new[] { (Anonymizer, "SUMMARY rules input ironfly other"), (Validator, "input ironfly ironfly other") })
        {
            var tab = await Open(name, _ => (200, name == Anonymizer ? "{}" : Outcome(pat1)));
            await tab.Input.FillAsync(Contact);
            await Expect(tab.At(name == Anonymizer ? "#summary" : "#other-summary")).ToContainTextAsync(name == Anonymizer ? "differing" : "0 only here");
            // After the last stop comes the page itself, then the first.
            for (var i = 0; i < 9 && await tab.At("body:not(:has(:focus))").CountAsync() == 0; i++) await tab.Page.Keyboard.PressAsync("Tab");
            var reached = new List<string>();
            foreach (var _ in stops.Split(' '))
            {
                await tab.Page.Keyboard.PressAsync("Tab");
                reached.Add(await tab.Page.EvaluateAsync<string>("""
                    (() => {
                      const e = document.activeElement;
                      const isShown = [e, e.parentElement].some(e => getComputedStyle(e).outlineStyle !== "none" && parseFloat(getComputedStyle(e).outlineWidth) > 0);
                      return (e.closest("[id]")?.id ?? e.tagName) + (isShown ? "" : " (not shown)");
                    })()
                    """));
            }
            Equal(stops, string.Join(" ", reached));
        }
    }),
    ("B9", "Screen readers get the names of the texts and lists, hear new counts, and skip line numbers and seconds", async () =>
    {
        var tab = await Open(Anonymizer);
        foreach (var name in new[] { "Rules", "Input" }) await Named(AriaRole.Textbox, name);
        await Expect(tab.Page.GetByRole(AriaRole.Status)).ToHaveIdAsync("summary");
        tab = await Open(Validator);
        await Named(AriaRole.Textbox, "Resource");
        foreach (var name in new[] { "Issues of Ironfly", "Issues of hl7" }) await Named(AriaRole.List, name);
        await Expect(tab.At("[role=status]")).ToHaveCountAsync(2);
        foreach (var id in new[] { "#ironfly-summary", "#other-summary" }) await Expect(tab.At(id)).ToHaveAttributeAsync("role", "status");
        foreach (var id in new[] { "#lines", "#time" }) await Expect(tab.At(id)).ToHaveAttributeAsync("aria-hidden", "true");

        Task Named(AriaRole role, string name) => Expect(tab.Page.GetByRole(role, new() { Name = name, Exact = true })).ToHaveCountAsync(1);
    }),

    // The anonymizer.
    ("A1", "Four columns: Rules, Input, Ironfly, Microsoft", async () =>
    {
        var tab = await Open(Anonymizer);
        await Expect(tab.At("summary, h2")).ToHaveTextAsync(new Regex[] { new("^Rules$"), new("^Input$"), new("^Ironfly$"), new("^Microsoft ") },
            new() { UseInnerText = true });
        var boxes = await tab.Boxes("#rules", "#input", "#ironfly", "#other");
        foreach (var (left, right) in boxes.Zip(boxes.Skip(1))) True(left.X + left.Width < right.X, "beside each other");
    }),
    ("A2", "A click on the strip at the left hides the rules, which gives their space to the others, or shows them again", async () =>
    {
        var tab = await Open(Anonymizer);
        var strip = (await tab.Boxes("summary", "#rules"));
        True(strip[0].X < strip[1].X && strip[0].Height > 500, "a strip at the left");
        await tab.At("summary").ClickAsync();
        await Expect(tab.At("#rules")).ToBeHiddenAsync();
        var others = await tab.Boxes("#input", "#ironfly", "#other");
        Near(strip[0].X + strip[0].Width + 12, others[0].X);
        Near(tab.Width - 12, others[2].X + others[2].Width);
        Near(others[0].Width, others[2].Width);
        await tab.At("summary").ClickAsync();
        await Expect(tab.At("#rules")).ToBeVisibleAsync();
    }),
    ("A3", "Lines that differ are marked in both results, and counted: `3 differing`. After an error there is no count", async () =>
    {
        var tab = await Open(Anonymizer, input => input == Patient
            ? (200, """{"resourceType":"Patient","active":false,"gender":"male"}""") : (422, "it broke"));
        await tab.At("#rules").FillAsync(Keep);
        await tab.Input.FillAsync(Patient);
        await Expect(tab.At("#summary")).ToHaveTextAsync("3 differing");
        await Expect(tab.At("#ironfly mark")).ToHaveTextAsync(["  \"active\": true,", "  \"birthDate\": \"1974-12-25\","]);
        await Expect(tab.At("#other mark")).ToHaveTextAsync(["  \"active\": false,"]);
        await tab.Input.FillAsync("""{"resourceType":"Patient","active":true}""");
        await Expect(tab.At("#other")).ToHaveTextAsync("it broke");
        await Expect(tab.At("#summary")).ToHaveTextAsync("");

        // The same lines in another place differ.
        const string Usual = """{"use":"usual"}""", Old = """{"use":"old"}""";
        tab = await Open(Anonymizer, _ => (200, $$"""{"resourceType":"Patient","name":[{{Old}},{{Usual}}]}"""));
        await tab.At("#rules").FillAsync(Keep);
        await tab.Input.FillAsync($$"""{"resourceType":"Patient","name":[{{Usual}},{{Old}}]}""");
        await Expect(tab.At("#summary")).ToHaveTextAsync("4 differing");
        await tab.Input.FillAsync("{}");
        await Expect(tab.At("#ironfly.error")).ToHaveCountAsync(1);
        await Expect(tab.At("#summary")).ToHaveTextAsync("");
    }),
    ("A4", "Both results have the properties in Ironfly's order, indented by 2 spaces", async () =>
    {
        var tab = await Open(Anonymizer, _ => (200, """{"name":[{"given":["Jim"],"use":"usual"}],"active":true,"resourceType":"Patient"}"""));
        await tab.At("#rules").FillAsync(Keep);
        await tab.Input.FillAsync("""{"resourceType":"Patient","active":true,"name":[{"use":"usual","given":["Jim"]}]}""");
        await Expect(tab.At("#summary")).ToHaveTextAsync("0 differing");
        foreach (var id in new[] { "#ironfly", "#other" })
            Equal("""
                {
                  "resourceType": "Patient",
                  "active": true,
                  "name": [
                    {
                      "use": "usual",
                      "given": [
                        "Jim"
                      ]
                    }
                  ]
                }
                """.ReplaceLineEndings("\n"), (await tab.At(id).TextContentAsync())!.TrimEnd());
    }),
    ("A5", "Numbers are shown as written: `75.50` stays `75.50`", async () =>
    {
        const string Quantity = """{"resourceType":"Observation","valueQuantity":{"value":75.50}}""";
        var tab = await Open(Anonymizer, _ => (200, Quantity));
        await tab.At("#rules").FillAsync(Keep);
        await tab.Input.FillAsync(Quantity);
        await Expect(tab.At("#ironfly")).ToContainTextAsync("\"value\": 75.50\n");
        await Expect(tab.At("#other")).ToContainTextAsync("\"value\": 75.50\n");
    }),
    ("A6", "Microsoft's tool runs 0.4 s after Ironfly's answer to the last change. Until it is there, the last result stays, and the count is `…`", async () =>
    {
        const string Older = """{"resourceType":"Patient","older":1}""", Last = """{"resourceType":"Patient","last":1}""";
        var tab = await Open(Anonymizer, input => (422, input), paused: true);
        var answer = tab.Hold(tab.Other, Last);
        await tab.Input.FillAsync(Older);
        await Expect(tab.At("#ironfly")).ToContainTextAsync("Patient.older");
        await tab.Page.Clock.RunForAsync(300);
        var slow = tab.Hold(Ironfly, Last);
        await tab.Input.FillAsync(Last);
        await tab.Page.Clock.RunForAsync(1000);
        slow.SetResult();
        await Expect(tab.At("#ironfly")).ToContainTextAsync("Patient.last");
        await tab.Page.Clock.RunForAsync(1000);
        await Until(() => tab.Asked.Contains((tab.Other, Last)));
        Equal("1700 " + Last, string.Join("; ", await tab.AskedAt(tab.Other)));
        await Expect(tab.At("#summary")).ToHaveTextAsync("…");
        answer.SetResult();
        await Expect(tab.At("#other")).ToHaveTextAsync(Last);
        await tab.Input.FillAsync(Older);
        await Expect(tab.At("#ironfly")).ToContainTextAsync("Patient.older");
        await Expect(tab.At("#other")).ToHaveTextAsync(Last);
        await Expect(tab.At("#summary")).ToHaveTextAsync("…");
    }),

    // The validator.
    ("V1", "The resource at the left, each line with its number beside it, also after scrolling. Lines don't wrap. "
        + "At the right, Ironfly's issues above those of HL7", async () =>
    {
        var tab = await Open(Validator);
        await tab.Input.FillAsync(string.Join("\n", Enumerable.Repeat(new string('a', 500), 100)));
        await Expect(tab.At("#numbers")).ToHaveTextAsync(string.Join("\n", Enumerable.Range(1, 100)));
        await Expect(tab.At("h2")).ToHaveTextAsync(new Regex[] { new("^Resource"), new("^Ironfly"), new("^HL7") }, new() { UseInnerText = true });
        var boxes = await tab.Boxes("#numbers", "#input", "#ironfly", "#other");
        True(boxes[0].X + boxes[0].Width <= boxes[1].X && boxes[1].X + boxes[1].Width < boxes[2].X, "numbers, resource, issues");
        True(boxes[2].X == boxes[3].X && boxes[2].Y + boxes[2].Height < boxes[3].Y, "Ironfly above HL7");
        foreach (var part in new[] { "#numbers", "#input" }) True(await tab.IsSeen(part), $"{part} to be seen");
        foreach (var scrolled in new[] { 0, 700 })
        {
            await tab.Input.EvaluateAsync("(e, top) => e.scrollTop = top", scrolled);
            // Where the first line of the text is, and of the numbers. Both have lines of 19 px, as L9 says.
            await Expect(tab.At("#numbers")).ToHaveJSPropertyAsync("offsetHeight", 1900);
            await Tab.Until(() => tab.Page.EvaluateAsync<bool>("""
                top => {
                  const [input, numbers] = ["input", "numbers"].map(id => document.getElementById(id));
                  const text = input.getBoundingClientRect().top + parseFloat(getComputedStyle(input).paddingTop) - input.scrollTop;
                  return input.scrollTop === top && input.scrollHeight === 100 * 19 + 16 && numbers.getBoundingClientRect().top === text;
                }
                """, scrolled), $"numbers level with the text at {scrolled} px");
        }
    }),
    ("V2", "A line with issues is marked by its worst: red for an error, amber for a warning, a gray bar for information", async () =>
    {
        var tab = await Open(Validator, _ => (200, Outcome(Issue("error", "a", "Patient", 1), Issue("warning", "b", "Patient", 2),
            Issue("information", "c", "Patient", 3), Issue("warning", "d", "Patient", 4), Issue("fatal", "e", "Patient", 5))));
        await tab.Input.FillAsync(Contact + "\n\n");
        await Expect(tab.At("#marks > div")).ToHaveCountAsync(5);
        // The marks are behind the text.
        Equal(None, await tab.Css("#input", "background-color"));
        var marks = await tab.At("#marks > div").EvaluateAllAsync<string[]>("""
            marks => marks.map(mark => {
              const { borderLeftColor, backgroundColor } = getComputedStyle(mark);
              const top = mark.getBoundingClientRect().top - document.getElementById("numbers").getBoundingClientRect().top;
              return `${top / 19 + 1} ${borderLeftColor} ${backgroundColor}`;
            }).sort()
            """);
        var (red, amber, gray) = ($"{Rgb("error")} {Rgb("error line")}", $"{Rgb("warning")} {Rgb("warning line")}", $"{Rgb("information")} {None}");
        Equal($"1 {red}; 2 {red}; 3 {gray}; 4 {amber}; 5 {red}", string.Join("; ", marks));
    }),
    ("V3", "Issues are sorted by severity, the worst first, then by line. Each has its severity, id, path, line and text. "
        + "HL7's `…/Patient#pat-1` is `pat-1`, and its `resource/*Patient/1*/.value.ofType(Quantity)` is `resource.value`", async () =>
    {
        var tab = await Open(Validator, _ => (200, Outcome(Issue("information", "a-1", "P.a", 1), Issue("warning", "b-1", "P.b", 12),
            Issue("warning", "c-1", "P.c", 2), Issue("error", R4 + "Period#per-1", "Bundle.entry[0].resource/*Patient/1*/.deceased.ofType(dateTime)", 3), Issue("fatal", null, "P.e", 9))));
        await Expect(tab.At("#other li")).ToHaveTextAsync(new[] { "fatal P.e line 9", "error per-1 Bundle.entry[0].resource.deceased line 3", "warning c-1 P.c line 2",
            "warning b-1 P.b line 12", "information a-1 P.a line 1" }.Select(row => new Regex($@"^{Regex.Escape(row).Replace(@"\ ", @"\s+")}\s+the text")), new() { UseInnerText = true });
    }),
    ("V4", "A click on an issue selects its line and scrolls to it. Without a line, it can't be clicked", async () =>
    {
        var tab = await Open(Validator, _ => (200, Outcome(Issue("error", "a-1", "Patient", 150), Issue("error", "b-1", "Patient", null))));
        await tab.Input.FillAsync("{\n" + string.Join("\n", Enumerable.Range(2, 300).Select(line => $"  \"line\": {line},")));
        await tab.At("#other button", "a-1").ClickAsync();
        await Expect(tab.Input).ToBeFocusedAsync();
        Equal("\"line\": 150,", await tab.Input.EvaluateAsync<string>("e => e.value.slice(e.selectionStart, e.selectionEnd)"));
        True(await tab.Input.EvaluateAsync<bool>("e => e.scrollTop < 149 * 19 && e.scrollTop + e.clientHeight > 150 * 19"), "line 150 is visible");
        await Expect(tab.At("#other button", "b-1")).ToBeDisabledAsync();
    }),
    ("V5", "`only here` marks an error or warning when the other list has nothing of the same rule at the same path, "
        + "nor anything else there except another rule. Information isn't compared", async () =>
    {
        // What HL7 reports for each input, and the ids of those marked in Ironfly's list and in its own.
        (string Input, object[] Issues, string[] Ours, string[] Theirs)[] cases =
        [
            (Contact.Replace("\"active\": true", "\"gender\": \"M\""), [Issue("error", R4 + "Patient#pat-9", "Patient.contact[0]", 2),
                Issue("error", "Terminology_TX_NoValid_16", "Patient.gender", 1), Issue("information", "Note", "Patient", 1)], ["pat-1", "dom-6"], ["pat-9"]),
            (Contact, [pat1, Issue("warning", "Some_Text", "Patient", 1)], [], []),
            // As the HL7 validator wrote them.
            ("""{"resourceType":"Observation","status":"final","code":{"text":"a"},"effectivePeriod":{"start":"2024-05-02","end":"2024-05-01"},"component":[{"valueString":"a"}]}""",
                [Issue("error", R4 + "Period#per-1", "Observation.effective.ofType(Period)", 1), Issue("error", "Validation_VAL_Profile_Minimum", "Observation.component[0]", 1,
                    $"Observation.component.code: minimum required = 1, but only found 0 (from {R4}Observation|4.0.1)"), Issue("warning", R4 + "DomainResource#dom-6", "Observation", 1),
                    Issue("warning", "All_observations_should_have_a_performer", "Observation", 1)], [], ["All_observations_should_have_a_performer"]),
            ("""{"resourceType":"Bundle","type":"collection","entry":[{"fullUrl":"http://example.org/Patient/1","resource":{"resourceType":"Patient","id":"1","contact":[{"gender":"female"}]}}]}""",
                [Issue("error", R4 + "Patient#pat-1", "Bundle.entry[0].resource/*Patient/1*/.contact[0]", 1), Issue("warning", R4 + "DomainResource#dom-6", "Bundle.entry[0].resource/*Patient/1*/", 1)], [], []),
            ("""{"resourceType":"Condition","clinicalStatus":{"coding":[{"system":"http://terminology.hl7.org/CodeSystem/condition-clinical","code":"going-on"}]},"subject":{"reference":"Patient/1"}}""",
                [Issue("error", "Unknown_Code_in_Version", "Condition.clinicalStatus.coding[0].code", 1), Issue("warning", R4 + "DomainResource#dom-6", "Condition", 1)], [], []),
            ("""{"resourceType":"Observation","status":"final","code":{"text":"a"},"valueString":1}""",
                [Issue("error", null, "Observation.value[x]", 1, "Error parsing JSON: the primitive value must be a string")], [], []),
            ("""{"resourceType":"Patient","x":1}""", [Issue("error", null, "Patient", 1, "Unrecognized property 'x'"), dom6], [], ["dom-6"]),
            ("""{"resourceType":"Patient","name":[{"given":[1]}]}""",
                [Issue("error", null, "Patient.name[0].given", 1, "Error parsing JSON: the primitive value must be a string"), dom6], [], ["dom-6"]),
        ];
        foreach (var (input, issues, ours, theirs) in cases)
        {
            var tab = await Open(Validator, _ => (200, Outcome(issues)));
            await tab.Input.FillAsync(input);
            await Expect(tab.At("#other-summary")).ToContainTextAsync($"{theirs.Length} only here");
            await Expect(tab.At("#ironfly-summary")).ToContainTextAsync($"{ours.Length} only here");
            await Expect(tab.At("#ironfly li:has(.only) .id")).ToHaveTextAsync(ours);
            await Expect(tab.At("#other li:has(.only) .id")).ToHaveTextAsync(theirs);
            if (theirs.Length == 0) continue;
            await Expect(tab.At("#other .only")).ToHaveTextAsync("only here");
            True(await tab.IsSeen("#other .only"), "`only here` to be seen");
        }
    }),
    ("V6", "Each heading counts: `6 errors, 2 warnings, 1 note · 1 only here`, or `failed`", async () =>
    {
        var tab = await Open(Validator, input => input != Contact ? (422, "it broke") : (200, Outcome(pat1, dom6,
            Issue("fatal", "a-1", "Patient.a", 1), Issue("information", "b", "Patient", 1), Issue("information", "c", "Patient", 1))));
        await tab.Input.FillAsync(Contact);
        await Expect(tab.At("#other-summary")).ToHaveTextAsync("2 errors, 1 warning, 2 notes · 1 only here");
        await Expect(tab.At("#ironfly-summary")).ToHaveTextAsync("1 error, 1 warning · 0 only here");
        await tab.Input.FillAsync("{}");
        await Expect(tab.At("#other-summary")).ToHaveTextAsync("failed");
    }),
    ("V7", "HL7 runs 0.8 s after the last change, one run at a time. Until then, its list is empty, and its heading says `running…` and counts the seconds", async () =>
    {
        var tab = await Open(Validator, input => (200, Outcome(Issue("error", "a", "Patient", 1, input))), paused: true);
        var first = tab.Hold(tab.Other, "1");
        await tab.Page.Clock.RunForAsync(500);
        await tab.Input.FillAsync("1");
        await Expect(tab.At("#other-summary")).ToHaveTextAsync("running…");
        await tab.Page.Clock.RunForAsync(3900);
        await Expect(tab.At("#time")).ToHaveTextAsync("3 s");
        await tab.Input.FillAsync("2");
        await tab.Page.Clock.RunForAsync(1000);
        await tab.Input.FillAsync("3");
        await tab.Page.Clock.RunForAsync(1000);
        await Until(() => tab.Asked.Contains((tab.Other, "1")));
        Equal("1300 1", string.Join("; ", await tab.AskedAt(tab.Other)));
        first.SetResult();
        await Until(() => tab.Asked.Contains((tab.Other, "3")));
        Equal("1300 1; 6400 3", string.Join("; ", await tab.AskedAt(tab.Other)));
        await Expect(tab.At("#other li")).ToHaveCountAsync(1);
        await Expect(tab.At("#time")).ToHaveTextAsync("");
        // At once, not only with Ironfly's answer.
        tab.Hold(Ironfly, "4");
        await tab.Input.FillAsync("4");
        await Expect(tab.At("#other-summary")).ToHaveTextAsync("running…");
        await Expect(tab.At("#other li")).ToHaveCountAsync(0);
    }),
    ("V8", "An issue keeps the keyboard focus when the lists are drawn again", async () =>
    {
        var tab = await Open(Validator);
        var answer = tab.Hold(tab.Other, Contact);
        await tab.Input.FillAsync(Contact);
        await Until(() => tab.Asked.Contains((tab.Other, Contact)));
        await tab.At("#ironfly button", "dom-6").FocusAsync();
        answer.SetResult();
        await Expect(tab.At("#other-summary")).ToHaveTextAsync(" · 0 only here");
        await Expect(tab.At("#ironfly button", "dom-6")).ToBeFocusedAsync();
    }),
    ("V9", "Up to 800 px wide, as on a phone, the lists are below the resource, which is 60% of the window high", async () =>
    {
        var tab = await Open(Validator);
        await tab.Page.SetViewportSizeAsync(801, 900);
        var boxes = await tab.Boxes("#editor", "#ironfly");
        True(boxes[0].X + boxes[0].Width < boxes[1].X, "beside each other at 801 px");
        await tab.Page.SetViewportSizeAsync(800, 900);
        boxes = await tab.Boxes("#editor", "#ironfly");
        True(boxes[0].Y + boxes[0].Height < boxes[1].Y && boxes[0].X == boxes[1].X, "below each other at 800 px");
        Equal("540", $"{boxes[0].Height}");
        boxes = await (await Open(Validator, phone: true)).Boxes("#editor", "#ironfly");
        True(boxes[0].Y + boxes[0].Height < boxes[1].Y, "below each other on a phone");
    }),

    // How they look. The colors are at the top.
    ("L1", "Color of an error", () => Colors("error", (Validator, "#other .error .severity", "color"), (Validator, "#failed pre", "color"), (Anonymizer, "#failed", "color"))),
    ("L2", "Color of a line with an error", () => Colors("error line", (Validator, "#marks .error", "background-color"))),
    ("L3", "Color of a warning", () => Colors("warning", (Validator, "#other .warning .severity", "color"))),
    ("L4", "Color of a line with a warning", () => Colors("warning line", (Validator, "#marks .warning", "background-color"))),
    ("L5", "Color of information and line numbers", () => Colors("information", (Validator, "#other .information .severity", "color"),
        (Validator, "#other .line", "color"), (Validator, "#numbers", "color"))),
    ("L6", "Color of a line that differs", () => Colors("differs", (Anonymizer, "mark", "background-color"))),
    ("L7", "`system-ui`, 15 px. 12 px around the page and between the columns, which are equally wide", async () =>
    {
        foreach (var (name, columns) in new[] { (Anonymizer, new[] { "#rules", "#input", "#ironfly", "#other" }), (Validator, ["#editor", "#ironfly"]) })
        {
            var tab = await Open(name);
            Equal("system-ui, sans-serif; 15px", await tab.Css("body", "font-family", "font-size"));
            var boxes = await tab.Boxes(columns);
            foreach (var (left, right) in boxes.Zip(boxes.Skip(1)))
            {
                Near(12, right.X - left.X - left.Width);
                Near(left.Width, right.Width);
            }
            Near(tab.Width - 12, boxes[^1].X + boxes[^1].Width);
            Near(tab.Height - 12, boxes[0].Y + boxes[0].Height);
            Near(12, (await tab.Boxes(name == Anonymizer ? "summary" : "#editor"))[0].X);
            Near(12 + 28, (await tab.Boxes("h2"))[0].Y); // Below the bar.
        }
    }),
    ("L8", "Headings: 15 px, bold, 28 px high. Their counts aren't bold", async () =>
    {
        foreach (var (name, counts) in new[] { (Anonymizer, new[] { "#summary" }), (Validator, ["#ironfly-summary", "#other-summary", "#time"]) })
        {
            var tab = await Open(name);
            Equal("15px; 700; 28px", await tab.Css("h2", "font-size", "font-weight", "height"));
            foreach (var count in counts) Equal("400", await tab.Css(count, "font-weight"));
        }
    }),
    ("L9", "JSON: `ui-monospace`, else Consolas, 13 px. In the validator, lines are 19 px high", async () =>
    {
        const string Font = "ui-monospace, Consolas, monospace; 13px";
        var tab = await Open(Anonymizer);
        foreach (var box in new[] { "#rules", "#input", "#ironfly", "#other" }) Equal(Font, await tab.Css(box, "font-family", "font-size"));
        tab = await Open(Validator);
        foreach (var text in new[] { "#input", "#numbers" }) Equal(Font + "; 19px", await tab.Css(text, "font-family", "font-size", "line-height"));
    }),
    ("L10", "Boxes: a 1 px gray line, no rounded corners. 8 px inside, but 4 px between line numbers and resource, and 4 px above an issue", async () =>
    {
        const string Line = "1px solid rgb(128, 128, 128); 0px";
        var tab = await Open(Anonymizer);
        foreach (var box in new[] { "#rules", "#input", "#ironfly", "#other" }) Equal(Line + "; 8px", await tab.Css(box, "border", "border-radius", "padding"));
        tab = await Open(Validator);
        foreach (var box in new[] { "#editor", "#ironfly", "#other" }) Equal(Line, await tab.Css(box, "border", "border-radius"));
        Equal("8px 8px 8px 4px", await tab.Css("#input", "padding"));
        await Expect(tab.At("#ironfly button")).Not.ToHaveCountAsync(0);
        Equal("4px 8px", await tab.Css("#ironfly button", "padding"));
    }),
    ("L11", "Issue: 13 px, with a 4 px bar at its left in the color of its severity. A fatal one is red too", async () =>
    {
        var tab = await Open(Validator, _ => (200, Outcome(Issue("fatal", "a", "Patient", 1), pat1, dom6, Issue("information", "b", "Patient", 1))));
        await Expect(tab.At("#other button")).ToHaveCountAsync(4);
        foreach (var (row, color) in new[] { "error", "error", "warning", "information" }.Index())
        {
            Equal($"13px; 4px solid {Rgb(color)}", await tab.Css($"#other li:nth-child({row + 1}) button", "font-size", "border-left"));
            await Color(tab, $"#other li:nth-child({row + 1}) .severity", "color", color);
        }
    }),
];

var chosen = tests.Where(test => args.Length == 0 || args.Contains(test.Id)).ToList();
var failures = 0;
using var several = new SemaphoreSlim(6);
foreach (var run in chosen.Select(test => (test.Id, test.What, Why: Run(test.Test))).ToList())
{
    var why = await run.Why;
    if (why is not null) failures++;
    Console.WriteLine($"{(why is null ? "ok  " : "FAIL")}  {run.Id,-3}  {run.What}{(why is null ? "" : $"\n{why}")}");
}
Console.WriteLine($"\n{chosen.Count} tests, {failures} failed");
return failures > 0 || chosen.Count == 0 ? 1 : 0;

async Task<string?> Run(Func<Task> test)
{
    await several.WaitAsync();
    try { await test(); return null; }
    catch (Exception e) { return e.Message.Trim(); }
    finally { several.Release(); }
}

// A page in a window of its own. `other` gives the status and answer of the other tool to an input: by default, it finds nothing.
async Task<Tab> Open(string name, Func<string, (int, string)>? other = null, bool dark = false, bool paused = false, bool phone = false)
{
    other ??= _ => (200, name == Anonymizer ? "{}" : Outcome());
    var size = phone ? new ViewportSize { Width = 375, Height = 812 } : new ViewportSize { Width = 1400, Height = 900 };
    var context = await browser.NewContextAsync(new() { ViewportSize = size, IsMobile = phone, ColorScheme = dark ? ColorScheme.Dark : ColorScheme.Light });
    var page = await context.NewPageAsync();
    page.SetDefaultTimeout(Tab.Patience);
    var tab = new Tab(page, Servers.Other(name));
    await tab.Watch(other);
    if (paused)
    {
        await page.Clock.InstallAsync(new() { TimeDate = DateTime.UnixEpoch });
        await page.Clock.PauseAtAsync(DateTime.UnixEpoch.AddSeconds(1));
    }
    await page.GotoAsync(servers.Address(name));
    return tab;
}

// Whether a color is right in light and dark. `#failed` stands for the other tool's result when it is an error.
async Task Colors(string color, params (string Page, string Selector, string Property)[] places)
{
    foreach (var dark in new[] { false, true })
        foreach (var (name, selector, property) in places)
        {
            var issues = Outcome(pat1, dom6, Issue("information", "a", "Patient", 3));
            var tab = await Open(name, _ => selector.StartsWith("#failed") ? (422, "it broke") : (200, name == Anonymizer ? "{}" : issues), dark);
            if (name == Validator) await tab.Input.FillAsync(Contact);
            if (selector.StartsWith("#failed")) await Expect(tab.At("#other")).ToHaveTextAsync("it broke");
            await Color(tab, selector.Replace("#failed", "#other"), property, color, dark);
        }
}

async Task Color(Tab tab, string selector, string property, string color, bool dark = false) => Equal(Rgb(color, dark), await tab.Css(selector, property));

string Rgb(string color, bool dark = false)
{
    var hex = Convert.FromHexString((dark ? colors[color].Dark : colors[color].Light)[1..]);
    return $"rgb({hex[0]}, {hex[1]}, {hex[2]})";
}

// As the HL7 validator writes it. Some have no line, or no id.
static object Issue(string severity, string? id, string path, int? line, string text = "the text") => new
{
    severity,
    extension = new[] { id is null ? null : Extension("message-id", new { valueCode = id }), line is null ? null : Extension("issue-line", new { valueInteger = line }) }
        .Where(extension => extension is not null),
    expression = new[] { path },
    details = new { text },
};
static object Extension(string name, object value) => value.GetType().GetProperties()
    .ToDictionary(p => p.Name, p => p.GetValue(value)!).Append(new("url", "http://hl7.org/fhir/StructureDefinition/operationoutcome-" + name)).ToDictionary();
static string Outcome(params object[] issue) => JsonSerializer.Serialize(new { resourceType = "OperationOutcome", issue });

static void Equal(string expected, string actual) => True(expected == actual, $"{expected}\n  but is {actual}");
static void Near(double expected, double actual) => True(Math.Abs(expected - actual) < 1, $"{expected} px\n  but is {actual}");
static void True(bool isTrue, string what) { if (!isTrue) throw new WrongException($"  expected {what}"); }
static Task Until(Func<bool> isTrue) => Tab.Until(() => Task.FromResult(isTrue()));

class WrongException(string message) : Exception(message);

/// The page, and what it asks the tools.
class Tab(IPage page, string other)
{
    // Notes when the page asks, by its own clock, and when it is done with an answer.
    const string Notes = """
        window.asked = []; window.answered = [];
        const send = window.fetch;
        window.fetch = async (url, options) => {
          asked.push([String(Date.now()), url, options.body]);
          const answer = await send(url, options);
          const text = answer.text.bind(answer);
          answer.text = async () => { const got = await text(); setTimeout(() => answered.push([url, options.body])); return got; };
          return answer;
        };
        """;
    readonly ConcurrentDictionary<(string, string), TaskCompletionSource> held = new();

    public IPage Page => page;
    public string Other => other;
    public int Width => page.ViewportSize!.Width;
    public int Height => page.ViewportSize!.Height;
    public ConcurrentQueue<(string Tool, string Input)> Asked { get; } = new();
    public ILocator Input => At("#input");
    public ILocator At(string selector, string? text = null) => page.Locator(selector, new() { HasText = text });

    public async Task Watch(Func<string, (int, string)> answer)
    {
        await page.AddInitScriptAsync(Notes);
        await page.RouteAsync(Servers.Runs, async route =>
        {
            var asked = Servers.Read(route.Request.Url, route.Request.PostData!);
            Asked.Enqueue(asked);
            if (held.TryGetValue(asked, out var until)) await until.Task;
            var (status, body) = asked.Tool == other ? answer(asked.Input) : default;
            await (asked.Tool == other ? route.FulfillAsync(new() { Status = status, Body = body }) : route.ContinueAsync());
        });
    }

    /// The tool's answer to `input` waits until the result is set.
    public TaskCompletionSource Hold(string tool, string input) => held[(tool, input)] = new(TaskCreationOptions.RunContinuationsAsynchronously);

    /// Waits until the page is done with that answer.
    public Task Answered(string tool, string input) => Until(async () =>
        (await page.EvaluateAsync<string[][]>("answered")).Any(a => Servers.Read(a[0], a[1]) == (tool, input)));

    /// How long to wait for anything, in ms: a busy computer can stall for some seconds.
    public const int Patience = 15_000;

    /// For what Playwright can't wait for.
    public static async Task Until(Func<Task<bool>> isTrue, string what = "a request or an answer")
    {
        for (var clock = Stopwatch.StartNew(); !await isTrue(); await Task.Delay(10))
            if (clock.ElapsedMilliseconds > Patience) throw new TimeoutException($"  waited too long for {what}");
    }

    /// When the page asked `tool`, in ms since it was opened, and what: `800 {}`.
    public async Task<IEnumerable<string>> AskedAt(string tool) => (await page.EvaluateAsync<string[][]>("asked"))
        .Select(a => (Time: long.Parse(a[0]) - 1000, Asked: Servers.Read(a[1], a[2])))
        .Where(a => a.Asked.Tool == tool).Select(a => $"{a.Time} {a.Asked.Input}");

    public async Task<string> Css(string selector, params string[] properties)
    {
        string[] values = [];
        // Without values, the page has just drawn another in its place.
        await Until(async () => !(values = await At(selector).First.EvaluateAsync<string[]>(
            "(e, names) => names.map(name => getComputedStyle(e).getPropertyValue(name))", properties)).Contains(""));
        return string.Join("; ", values);
    }

    /// Not hidden, see-through or without color.
    public Task<bool> IsSeen(string selector) => At(selector).First.EvaluateAsync<bool>(
        "e => e.checkVisibility({ opacityProperty: true, visibilityProperty: true }) && getComputedStyle(e).color !== 'rgba(0, 0, 0, 0)'");

    public async Task<LocatorBoundingBoxResult[]> Boxes(params string[] selectors)
    {
        var boxes = new List<LocatorBoundingBoxResult>();
        foreach (var selector in selectors) boxes.Add(await At(selector).First.BoundingBoxAsync() ?? throw new WrongException($"  expected {selector} to have a box"));
        return [.. boxes];
    }
}

/// All that depends on how the pages are served: one program, which prints its address.
sealed class Servers(Process process, string address) : IDisposable
{
    public const string Runs = "**/api/*";
    public static string Other(string name) => name == "anonymizer" ? "microsoft" : "hl7";
    public string Address(string name) => $"{address}/{name}";

    /// The tool and the input of a request: `/api/hl7` gets the input itself, `/api/microsoft` gets `{"rules":"…","input":"…"}`.
    public static (string Tool, string Input) Read(string url, string body)
    {
        var name = url[(url.LastIndexOf('/') + 1)..];
        if (name is "validate" or "hl7") return (name == "hl7" ? name : "ironfly", body);
        using var json = JsonDocument.Parse(body);
        return (name == "anonymize" ? "ironfly" : name, json.RootElement.GetProperty("input").GetString()!);
    }

    public static Servers? Start()
    {
        var root = Path.GetDirectoryName(Check.Tests)!;
        using var cargo = Process.Start(new ProcessStartInfo("cargo", ["build", "--quiet", "-p", "ironfly-web"]) { WorkingDirectory = root })!;
        cargo.WaitForExit();
        if (cargo.ExitCode != 0) return null;
        var start = new ProcessStartInfo(Path.Combine(root, "target", "debug", "ironfly-web")) { RedirectStandardOutput = true };
        start.Environment["LISTEN"] = "127.0.0.1:0";
        var process = Process.Start(start)!;
        return new(process, process.StandardOutput.ReadLine()!);
    }

    public void Dispose()
    {
        process.Kill();
        process.Dispose();
    }
}
