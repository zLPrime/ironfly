//! The rules of single resources, as in `types.rs`. Those of StructureDefinition and TestScript aren't here,
//! nor any other that `holds` doesn't know: `rules.rs` reports their names.

use crate::{tree::Node, types::is_ordered};
use ironfly::Element;
use std::collections::HashSet;

const ALLERGY: &str = "http://terminology.hl7.org/CodeSystem/allergyintolerance-verification";
const VERIFICATION: &str = "http://terminology.hl7.org/CodeSystem/condition-ver-status";
const CLINICAL: &str = "http://terminology.hl7.org/CodeSystem/condition-clinical";
const CATEGORY: &str = "http://terminology.hl7.org/CodeSystem/condition-category";
const SCOPE: &str = "http://terminology.hl7.org/CodeSystem/consentscope";
const UCUM: &str = "http://unitsofmeasure.org";
const WRONG: &str = "entered-in-error";

/// `None` if the rule isn't one of these.
pub fn holds(key: &str, context: &str, n: Node) -> Option<bool> {
    let kind = |values: &[&str]| n.is("type", values);
    let is_true = |path: &str| n.is(path, &["true"]);
    let every = |path: &str, holds: &dyn Fn(Node) -> bool| n.all(path).into_iter().all(holds);
    Some(match key {
        "bdl-1" => !n.has("total") || kind(&["searchset", "history"]),
        "bdl-2" => !n.has("entry.search") || kind(&["searchset"]),
        "bdl-3" => {
            let needs = kind(&["batch", "transaction", "history"]);
            every("entry", &|entry| entry.has("request") == needs)
        }
        "bdl-4" => {
            let needs = kind(&["batch-response", "transaction-response", "history"]);
            every("entry", &|entry| entry.has("response") == needs)
        }
        "bdl-5" => n.has_any(&["resource", "request", "response"]),
        "bdl-7" => {
            let named = n
                .all("entry")
                .into_iter()
                .filter(|entry| entry.has("fullUrl"));
            let names = named.map(|e| (e.text("fullUrl"), e.text("resource.meta.versionId")));
            kind(&["history"]) || is_distinct(names)
        }
        "bdl-8" => !n.text("fullUrl").contains("/_history/"),
        "bdl-9" => !kind(&["document"]) || n.has("identifier.system") && n.has("identifier.value"),
        "bdl-10" => !kind(&["document"]) || n.has("timestamp"),
        "bdl-11" => !kind(&["document"]) || starts_with(n, "Composition"),
        "bdl-12" => !kind(&["message"]) || starts_with(n, "MessageHeader"),
        "inv-1" if context == "Parameters.parameter" => {
            n.count(&["value[x]", "resource"]) + usize::from(n.has("part")) == 1
        }
        "inv-1" if context == "Task" => is_ordered(n, "authoredOn", "lastModified"),

        "ait-1" => n.has_code("verificationStatus", ALLERGY, WRONG) || n.has("clinicalStatus"),
        "ait-2" => !n.has_code("verificationStatus", ALLERGY, WRONG) || !n.has("clinicalStatus"),
        "app-1" => n.has_any(&["type", "actor"]),
        "app-2" => n.has("start") == n.has("end"),
        "app-3" => {
            n.has("start") && n.has("end") || n.is("status", &["proposed", "cancelled", "waitlist"])
        }
        // R4's FHIRPath has `no-show`, but the code is `noshow`: https://hl7.org/fhir/R4/valueset-appointmentstatus.html
        "app-4" => !n.has("cancelationReason") || n.is("status", &["noshow", "cancelled"]),
        "apr-1" => n.has_any(&["participantType", "actor"]),
        "sev-1" => !n.has("name") || !n.has("query"),
        "cpl-3" => !n.has("detail") || !n.has("reference"),
        "cmp-1" => n.has_any(&["text", "entry", "section"]),
        "cmp-2" | "lst-1" => !n.has("emptyReason") || !n.has("entry"),
        "con-1" => n.has_any(&["summary", "assessment"]),
        "con-2" => n.has_any(&["code", "detail"]),
        "con-3" => {
            n.has("clinicalStatus")
                || n.has_code("verificationStatus", VERIFICATION, WRONG)
                || !n.has_code("category", CATEGORY, "problem-list-item")
        }
        "con-4" => {
            let ended = ["resolved", "remission", "inactive"];
            !n.has("abatement[x]")
                || ended
                    .iter()
                    .any(|code| n.has_code("clinicalStatus", CLINICAL, code))
        }
        "con-5" => {
            !n.has_code("verificationStatus", VERIFICATION, WRONG) || !n.has("clinicalStatus")
        }
        "ppc-1" => n.has_any(&["policy", "policyRule"]),
        // R4's FHIRPath has the system `something`, but it is `consentscope`: https://hl7.org/fhir/R4/valueset-consent-scope.html
        "ppc-2" => n.has("patient") || !n.has_code("scope", SCOPE, "patient-privacy"),
        "ppc-3" => n.has("patient") || !n.has_code("scope", SCOPE, "research"),
        "ppc-4" => n.has("patient") || !n.has_code("scope", SCOPE, "adr"),
        "ppc-5" => n.has("patient") || !n.has_code("scope", SCOPE, "treatment"),
        "ces-1" => n.has("category") != n.has("productOrService"),
        "fhs-1" => !n.has("age[x]") || !n.has("born[x]"),
        "fhs-2" => n.has("age[x]") || !n.has("estimatedAge"),
        "gol-1" => !n.has("detail[x]") || n.has("measure"),
        "grp-1" => !n.has("member") || is_true("actual"),
        "imm-1" => n.has_any(&["documentType", "reference"]),
        "imr-1" => n.has_any(&["vaccineCode", "targetDisease"]),
        "ipn-1" | "org-1" => n.has_any(&["identifier", "name"]),
        "lnk-1" => n.count(&["item"]) > 1,
        "lst-2" => n.is("mode", &["changes"]) || !n.has("entry.deleted"),
        "lst-3" => n.is("mode", &["working"]) || !n.has("entry.date"),
        "mrp-1" => !kind(&["data-collection"]) || !n.has("group"),
        "mrp-2" => every("group.stratifier.stratum", &|s| {
            s.has("value") != s.has("component")
        }),
        "mad-1" => n.has_any(&["dose", "rate[x]"]),
        "mdd-1" => is_ordered(n, "whenPrepared", "whenHandedOver"),
        "msq-3" => n.is("coordinateSystem", &["0", "1"]),
        "msq-5" => n.has("chromosome") == n.has("genomeBuild"),
        "msq-6" => {
            n.count(&[
                "genomeBuild",
                "referenceSeqId",
                "referenceSeqPointer",
                "referenceSeqString",
            ]) == 1
        }
        "nor-1" => n.has_any(&["oralDiet", "supplement", "enteralFormula"]),
        "obs-3" => n.has_any(&["low", "high", "text"]),
        "obs-6" => !n.has("dataAbsentReason") || !n.has("value[x]"),
        "obs-7" => {
            let codings =
                |path: &str| -> HashSet<_> { n.all(path).into_iter().map(coding).collect() };
            !n.has("value[x]")
                || codings("code.coding").is_disjoint(&codings("component.code.coding"))
        }
        "org-2" | "org-3" => !n.is("use", &["home"]),
        "pat-1" => n.has_any(&["name", "telecom", "address", "organization"]),
        "prr-1" => !n.has("orderDetail") || n.has("code"),
        "qrs-1" => !n.has("answer") || !n.has("item"),
        "ras-1" => every("low", &is_percent) && every("high", &is_percent),
        "ras-2" => n
            .element("probability[x]")
            .and_then(Element::as_f64)
            .is_none_or(|p| p <= 100.0),
        "rqg-1" => n.has("resource") != n.has("action"),

        "cpb-1" => n.has_any(&["rest", "messaging", "document"]),
        "cpb-2" | "tcp-2" => n.has_any(&["description", "software", "implementation"]),
        "cpb-3" => !n.has("messaging.endpoint") || n.is("kind", &["instance"]),
        "cpb-7" => is_distinct(
            n.all("document")
                .iter()
                .map(|d| (d.text("profile"), d.text("mode"))),
        ),
        "cpb-9" => is_distinct(values(n, "resource.type")),
        "cpb-12" => is_distinct(values(n, "searchParam.name")),
        "cpb-14" | "tcp-3" => !n.is("kind", &["instance"]) || n.has("implementation"),
        "cpb-15" | "tcp-4" => {
            !n.is("kind", &["capability"]) || !n.has("implementation") && n.has("software")
        }
        "cpb-16" | "tcp-5" => {
            !n.is("kind", &["requirements"]) || !n.has_any(&["implementation", "software"])
        }
        "tcp-1" => n.count(&["version"]) < 2 || every("version", &|version| version.has("code")),
        "csd-1" => is_distinct(
            inside(n, "concept")
                .into_iter()
                .flat_map(|concept| values(concept, "code")),
        ),
        "cmd-1" => !n.is("equivalence", &["narrower", "inexact"]) || n.has("comment"),
        "cmd-2" => !n.is("mode", &["fixed"]) || n.has("code"),
        "cmd-3" => !n.is("mode", &["other-map"]) || n.has("url"),
        "mea-1" => every("group.stratifier", &|s| {
            s.has_any(&["code", "description", "criteria"]) != s.has("component")
        }),
        "md-1" => {
            !n.has("max")
                || n.is("max", &["*"])
                || n.text("max").parse::<u32>().is_ok_and(|max| max > 0)
        }
        "nsd-1" => !n.is("kind", &["root"]) || every("uniqueId", &|id| !id.is("type", &["uuid"])),
        "nsd-2" => {
            let preferred = n
                .all("uniqueId")
                .into_iter()
                .filter(|id| id.is("preferred", &["true"]));
            is_distinct(preferred.flat_map(|id| values(id, "type")))
        }
        "opd-1" => n.has_any(&["type", "part"]),
        "opd-2" => !n.has("searchType") || kind(&["string"]),
        "opd-3" => !n.has("targetProfile") || kind(&["Reference", "canonical"]),
        "que-1" => match &*n.text("type") {
            "group" => n.has("item"),
            "display" => !n.has("item"),
            _ => true,
        },
        "que-2" => is_distinct(
            inside(n, "item")
                .into_iter()
                .flat_map(|item| values(item, "linkId")),
        ),
        "que-3" => !kind(&["display"]) || !n.has("code"),
        "que-4" => !n.has("answerOption") || !n.has("answerValueSet"),
        "que-5" => {
            let types = [
                "choice",
                "open-choice",
                "decimal",
                "integer",
                "date",
                "dateTime",
                "time",
                "string",
                "quantity",
            ];
            kind(&types) || !n.has_any(&["answerOption", "answerValueSet"])
        }
        "que-6" => !kind(&["display"]) || !n.has_any(&["required", "repeats"]),
        "que-7" => {
            let answer = n.element("answer[x]");
            !n.is("operator", &["exists"]) || answer.is_none_or(|a| a.type_name() == "boolean")
        }
        "que-8" => !kind(&["group", "display"]) || !n.has("initial"),
        "que-9" => !kind(&["display"]) || !n.has("readOnly"),
        "que-10" => {
            let types = [
                "boolean",
                "decimal",
                "integer",
                "string",
                "text",
                "url",
                "open-choice",
            ];
            kind(&types) || !n.has("maxLength")
        }
        "que-11" => !n.has("answerOption") || !n.has("initial"),
        // Its FHIRPath has `> 2`, but its text says "more than one".
        "que-12" => n.count(&["enableWhen"]) < 2 || n.has("enableBehavior"),
        "que-13" => is_true("repeats") || n.count(&["initial"]) < 2,
        "spd-1" => !n.has("xpath") || n.has("xpathUsage"),
        "spd-2" => !n.has("chain") || kind(&["reference"]),
        "smp-1" => !n.has("element") || n.has("context"),
        "smp-2" => !n.has("context") || n.has("contextType"),
        "vsd-1" => n.has_any(&["valueSet", "system"]),
        "vsd-2" => !n.has_any(&["concept", "filter"]) || n.has("system"),
        "vsd-3" => !n.has("concept") || !n.has("filter"),
        "vsd-6" => n.has_any(&["code", "display"]),
        "vsd-9" => n.has("code") || is_true("abstract"),
        "vsd-10" => !n.has("code") || n.has("system"),
        // Each resource that defines something has one, such as `mea-0`.
        _ if key.ends_with("-0") => !n.has("name") || is_program_name(&n.text("name")),
        _ => return None,
    })
}

fn is_distinct<T: Eq + std::hash::Hash>(items: impl IntoIterator<Item = T>) -> bool {
    let mut seen = HashSet::new();
    items.into_iter().all(|item| seen.insert(item))
}

fn values<'a>(n: Node<'a>, path: &str) -> Vec<std::borrow::Cow<'a, str>> {
    n.all(path).into_iter().map(Node::value).collect()
}

/// Every element of this name, also inside each other.
fn inside<'a>(n: Node<'a>, name: &str) -> Vec<Node<'a>> {
    let named = n
        .descendants()
        .into_iter()
        .filter(|(found, _)| *found == name);
    named.map(|(_, node)| node).collect()
}

fn starts_with(bundle: Node, name: &str) -> bool {
    let first = bundle
        .all("entry")
        .first()
        .map(|entry| entry.all("resource"));
    first.is_some_and(|resource| resource.iter().any(|r| r.type_name() == name))
}

fn coding(n: Node) -> [String; 4] {
    ["system", "version", "code", "display"].map(|name| n.text(name).into_owned())
}

fn is_percent(n: Node) -> bool {
    n.is("code", &["%"]) && n.is("system", &[UCUM])
}

/// `[A-Z]([A-Za-z0-9_]){0,254}`
fn is_program_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_uppercase())
        && name.len() <= 255
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
