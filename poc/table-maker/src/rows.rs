//! Makes the rows of a resource.

use crate::{
    cell::{Cell, Primitive, quoted, type_name},
    view::{Column, Each, Find, Select, View, context},
};
use ironfly::{Element, Resource};
use ironfly_fhirpath::{Context, Item};

type Row = Vec<Cell>;

/// What a view makes of one resource. A Bundle can have many.
pub struct Rows<'v> {
    columns: Vec<&'v Column>,
    rows: Vec<Row>,
}

impl Rows<'_> {
    /// A line for each row, such as `23,1974-12-25`, without the header.
    pub fn csv(&self) -> String {
        let line = |row: &Row| {
            let cells: Vec<_> = row.iter().map(Cell::csv).collect();
            match cells.join(",") {
                // Many programs skip an empty line.
                line if line.is_empty() => "\"\"\n".into(),
                line => line + "\n",
            }
        };
        self.rows.iter().map(line).collect()
    }

    /// A JSON object for each row, such as `{"id":"23","born":"1974-12-25"}`, each on its own line.
    pub fn ndjson(&self) -> String {
        let line = |row: &Row| {
            let fields = self.columns.iter().zip(row);
            let field =
                |(c, cell): (&&Column, &Cell)| format!("{}:{}", quoted(&c.name), cell.json());
            let fields: Vec<_> = fields.map(field).collect();
            format!("{{{}}}\n", fields.join(","))
        };
        self.rows.iter().map(line).collect()
    }
}

impl View {
    /// The names of the columns, such as `id,born`, as the first line of a CSV file.
    pub fn csv_header(&self) -> String {
        let names: Vec<_> = self.select.columns().iter().map(|c| &*c.name).collect();
        names.join(",") + "\n"
    }

    /// The rows of a resource, or of each resource in a Bundle. Fails if one has an error, and then gives none.
    /// A column has the same type in the rows of every call, so use a new view for each table.
    pub fn rows(&mut self, json: &str) -> Result<Rows<'_>, String> {
        let resource = ironfly::parse(json).map_err(lines)?;
        let mut context = context(&self.constants, Some(&resource));
        let columns = self.select.columns();
        let mut types = self.types.clone();
        let mut resource_rows = |resource| {
            let rows = self.resource_rows(resource, &mut context)?;
            check_types(&columns, &rows, &mut types)?;
            Ok(rows)
        };
        let mut rows = Vec::new();
        if resource.resource_type() == "Bundle" && self.resource != "Bundle" {
            for (i, entry) in resource.all("entry").enumerate() {
                if let Some(inside) = entry.get("resource").and_then(Element::resource) {
                    let more: Result<_, String> = resource_rows(inside);
                    rows.extend(more.map_err(|e| format!("Bundle.entry[{i}].resource: {e}"))?);
                }
            }
        } else {
            rows = resource_rows(&resource)?;
        }
        self.types = types;
        Ok(Rows { columns, rows })
    }

    fn resource_rows(
        &self,
        resource: &Resource,
        context: &mut Context,
    ) -> Result<Vec<Row>, String> {
        if resource.resource_type() != self.resource {
            return Ok(Vec::new());
        }
        let item = Item::from(resource);
        context.constant("rowIndex", 0);
        for condition in &self.conditions {
            if !condition.holds(&item, context)? {
                return Ok(Vec::new());
            }
        }
        select_rows(&self.select, &item, 0, context)
    }
}

/// All values of a column have one type:
/// <https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition.html#column-types>
///
/// `types` has those of the rows before. A column that declares its type has checked each value.
fn check_types(
    columns: &[&Column],
    rows: &[Row],
    types: &mut [Option<Primitive>],
) -> Result<(), String> {
    for row in rows {
        for ((column, cell), known) in columns.iter().zip(row).zip(&mut *types) {
            if column.declared.is_some() {
                continue;
            }
            for found in cell.types() {
                let first = known.get_or_insert(found);
                if first.0 != found.0 {
                    let why = format!("has values of two types, {} and {}", first.0, found.0);
                    return Err(format!("{}: {why}", column.name));
                }
            }
        }
    }
    Ok(())
}

/// `index` is the `%rowIndex` of the item.
fn select_rows(
    select: &Select,
    item: &Item,
    index: i32,
    context: &mut Context,
) -> Result<Vec<Row>, String> {
    // A select before this one may have changed it.
    context.constant("rowIndex", index);
    let mut items = Vec::new();
    match &select.each {
        Each::Same => return item_rows(select, item, index, context),
        Each::Item(path) => items = path.find(item, context)?,
        Each::ItemOrNull(path) => {
            items = path.find(item, context)?;
            if items.is_empty() {
                context.constant("rowIndex", 0);
                let columns = select.columns().into_iter();
                let row: Result<Row, _> = columns.map(|c| c.null(item, context)).collect();
                return Ok(vec![row?]);
            }
        }
        Each::Repeat(paths) => repeat(paths, item, 0, context, &mut items)?,
    }
    let mut rows = Vec::new();
    for (index, item) in (0..).zip(&items) {
        rows.extend(item_rows(select, item, index, context)?);
    }
    Ok(rows)
}

fn item_rows(
    select: &Select,
    item: &Item,
    index: i32,
    context: &mut Context,
) -> Result<Vec<Row>, String> {
    context.constant("rowIndex", index);
    let columns = select
        .columns
        .iter()
        .map(|column| column.cell(item, context));
    let mut rows = vec![columns.collect::<Result<Row, _>>()?];
    for inside in &select.selects {
        rows = cross(&rows, &select_rows(inside, item, index, context)?);
    }
    if !select.union.is_empty() {
        let mut all = Vec::new();
        for part in &select.union {
            all.extend(select_rows(part, item, index, context)?);
        }
        rows = cross(&rows, &all);
    }
    Ok(rows)
}

/// Each row of `left` with each of `right`.
fn cross(left: &[Row], right: &[Row]) -> Vec<Row> {
    let with_each = |row: &Row| {
        let both = |other: &Row| row.iter().chain(other).cloned().collect();
        right.iter().map(both).collect::<Vec<Row>>()
    };
    left.iter().flat_map(with_each).collect()
}

/// Each item, then those inside it, before the next one.
fn repeat<'a>(
    paths: &[Find],
    item: &Item<'a>,
    depth: usize,
    context: &Context,
    items: &mut Vec<Item<'a>>,
) -> Result<(), String> {
    for path in paths {
        for found in path.find(item, context)? {
            // `parse` allows no more levels, so this one isn't inside the one before, such as with `$this`.
            if depth > 100 {
                return Err(path.error("repeats without an end"));
            }
            items.push(found.clone());
            repeat(paths, &found, depth + 1, context, items)?;
        }
    }
    Ok(())
}

impl Find {
    fn find<'a>(&self, item: &Item<'a>, context: &Context) -> Result<Vec<Item<'a>>, String> {
        let found = self.path.evaluate_with(item.clone(), context);
        found.map_err(|e| self.error(e))
    }

    fn error(&self, why: impl std::fmt::Display) -> String {
        format!("{}: {why}", self.text)
    }

    /// Whether it is true. Nothing isn't.
    fn holds(&self, item: &Item, context: &Context) -> Result<bool, String> {
        match self.find(item, context)?.as_slice() {
            [] => Ok(false),
            [item] if type_name(item) == "boolean" => Ok(item.as_bool() == Some(true)),
            [_] => Err(self.error("not a boolean")),
            items => Err(self.error(format!("{} values, not one boolean", items.len()))),
        }
    }
}

impl Column {
    /// Its value if `forEachOrNull` finds nothing.
    fn null(&self, item: &Item, context: &Context) -> Result<Cell, String> {
        match self.find.text.trim() {
            "%rowIndex" => self.cell(item, context),
            _ => Ok(Cell::Null),
        }
    }

    fn cell(&self, item: &Item, context: &Context) -> Result<Cell, String> {
        let items = self.find.find(item, context)?;
        let cells = items.iter().map(|item| {
            let cell = Cell::new(item, &self.name, self.declared);
            cell.map_err(|e| self.find.error(e))
        });
        let mut cells = cells.collect::<Result<Vec<_>, _>>()?;
        match cells.len() {
            _ if self.is_list => Ok(Cell::List(cells)),
            0 | 1 => Ok(cells.pop().unwrap_or(Cell::Null)),
            count => {
                let why = format!("{count} values, but {} isn't a collection", self.name);
                Err(self.find.error(why))
            }
        }
    }
}

/// Such as `INVALID_TYPE Patient.active: not a boolean`.
pub fn lines(errors: Vec<ironfly::Error>) -> String {
    let line = |e: &ironfly::Error| match e.path.as_str() {
        "" => format!("{}: {}", e.category, e.message),
        path => format!("{} {path}: {}", e.category, e.message),
    };
    errors.iter().map(line).collect::<Vec<_>>().join("; ")
}
