//! The team livery a new profile starts with: `<default_livery>` of
//! `frontend/persistentdataupdate.xml` (docs/GARAGE_WORLD.md).
use crate::{Error, Result, fail};
use quick_xml::{Reader, events::Event};

/// Ids in the career tables `livery_number`, `livery_pattern` and
/// `livery_colour`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DefaultLivery {
    pub number: i32,
    pub pattern: i32,
    pub colours: [i32; 3],
}

const ITEMS: [&str; 5] =
    ["livery_number", "livery_pattern", "livery_primary_colour", "livery_secondary_colour", "livery_tertiary_colour"];

pub fn read(xml: &str) -> Result<DefaultLivery> {
    let mut reader = Reader::from_str(xml);
    let mut inside = false;
    let mut ids = [None; ITEMS.len()];
    loop {
        let event = reader.read_event().map_err(|_| Error {
            offset: reader.buffer_position() as usize,
            message: "invalid profile defaults XML",
        })?;
        let item = match &event {
            Event::Start(node) if node.name().as_ref() == b"default_livery" => {
                inside = true;
                continue;
            }
            Event::End(node) if node.name().as_ref() == b"default_livery" => break,
            Event::Start(node) | Event::Empty(node) if inside && node.name().as_ref() == b"item" => node,
            Event::Eof => break,
            _ => continue,
        };
        let value = |key: &[u8]| -> Result<String> {
            for attribute in item.attributes() {
                let attribute = attribute.map_err(|_| Error { offset: 0, message: "invalid default livery attribute" })?;
                if attribute.key.as_ref() == key {
                    return Ok(attribute
                        .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                        .map_err(|_| Error { offset: 0, message: "invalid default livery value" })?
                        .into_owned());
                }
            }
            fail(0, "default livery attribute absent")
        };
        let name = value(b"data")?;
        if let Some(slot) = ITEMS.iter().position(|item| *item == name) {
            let id = value(b"id")?.parse().map_err(|_| Error { offset: 0, message: "default livery id is not a number" })?;
            ids[slot] = Some(id);
        }
    }
    let [Some(number), Some(pattern), Some(a), Some(b), Some(c)] = ids else {
        return fail(0, "default livery is incomplete");
    };
    Ok(DefaultLivery { number, pattern, colours: [a, b, c] })
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<xml><other><item data="livery_number" id="1"/></other><default_livery>
        <item data="livery_number" id="18" /><item data="livery_pattern" id="53" />
        <item data="livery_primary_colour" id="48" /><item data="livery_secondary_colour" id="61" />
        <item data="livery_tertiary_colour" id="65" /></default_livery></xml>"#;

    #[test]
    fn reads_only_the_default_livery_block() {
        assert_eq!(read(XML).unwrap(), DefaultLivery { number: 18, pattern: 53, colours: [48, 61, 65] });
    }

    #[test]
    fn an_incomplete_or_malformed_block_is_an_error() {
        assert!(read("<xml></xml>").is_err());
        assert!(read(&XML.replace("livery_pattern", "something")).is_err());
        assert!(read(&XML.replace("\"53\"", "\"x\"")).is_err());
    }
}
