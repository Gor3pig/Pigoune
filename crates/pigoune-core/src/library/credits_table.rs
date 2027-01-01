use super::Asset;

const BYTE_ORDER_MARK: &str = "\u{feff}";
const LINE_END: &str = "\r\n";
const READ_AS_FORMULAS: [char; 5] = ['=', '+', '-', '\t', '\r'];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreditsTable {
    pub file_name: String,
    pub headings: [String; 5],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Credits {
    name: String,
    author: String,
    license: String,
    source: String,
}

impl Credits {
    pub(super) fn of(asset: &Asset) -> Self {
        Self {
            name: asset.display_name.clone(),
            author: asset.author.clone(),
            license: asset.license.clone(),
            source: asset.source_url.clone(),
        }
    }

    pub(super) fn are_known(&self) -> bool {
        [&self.author, &self.license, &self.source]
            .iter()
            .any(|value| !value.trim().is_empty())
    }
}

pub(super) fn written(headings: &[String; 5], lines: &[(String, Credits)]) -> String {
    let mut table = BYTE_ORDER_MARK.to_owned();
    push_line(&mut table, headings.each_ref().map(String::as_str));
    for (file, credits) in lines {
        push_line(
            &mut table,
            [
                file,
                &credits.name,
                &credits.author,
                &credits.license,
                &credits.source,
            ],
        );
    }
    table
}

fn push_line(table: &mut String, cells: [&str; 5]) {
    table.push_str(&cells.map(cell).join(","));
    table.push_str(LINE_END);
}

fn cell(value: &str) -> String {
    let is_a_function = value.starts_with('@') && value.contains('(');
    let guard = if is_a_function || value.starts_with(READ_AS_FORMULAS) {
        "'"
    } else {
        ""
    };
    if value.contains([',', ';', '"', '\n', '\r', '\t']) {
        format!("\"{guard}{}\"", value.replace('"', "\"\""))
    } else {
        format!("{guard}{value}")
    }
}

#[cfg(test)]
mod tests {
    use super::cell;

    #[test]
    fn a_cell_keeps_its_text_whatever_it_contains() {
        assert_eq!(cell("Ada"), "Ada");
        assert_eq!(cell("@ada"), "@ada");
        assert_eq!(cell("Ada, Bob"), "\"Ada, Bob\"");
        assert_eq!(cell("the \"real\" one"), "\"the \"\"real\"\" one\"");
        assert_eq!(cell("one\ntwo"), "\"one\ntwo\"");
    }

    #[test]
    fn a_text_is_never_taken_for_a_formula() {
        assert_eq!(cell("=1+1"), "'=1+1");
        assert_eq!(cell("=A1,B1"), "\"'=A1,B1\"");
        assert_eq!(cell("@SUM(1+1)"), "'@SUM(1+1)");
    }
}
