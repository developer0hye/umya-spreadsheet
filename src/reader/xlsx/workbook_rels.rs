use super::driver::*;
use super::XlsxError;
use crate::helper::const_str::*;
use crate::structs::Spreadsheet;
use quick_xml::events::Event;
use quick_xml::{
    name::{Namespace, ResolveResult},
    NsReader,
};
use std::{io, result};

pub(crate) fn read<R: io::Read + io::Seek>(
    arv: &mut zip::read::ZipArchive<R>,
    spreadsheet: &mut Spreadsheet,
) -> result::Result<Vec<(String, String, String)>, XlsxError> {
    let r = io::BufReader::new(zip_by_name(arv, PKG_WORKBOOK_RELS)?);
    let mut reader = NsReader::from_reader(r);
    reader.config_mut().trim_text(true);

    let mut result: Vec<(String, String, String)> = Vec::new();

    xml_read_loop!(
        reader,
        Event::Start(ref e) | Event::Empty(ref e) => {
            let (namespace, local_name) = reader.resolver().resolve_element(e.name());
            if namespace == ResolveResult::Bound(Namespace(REL_NS.as_bytes()))
                && local_name.as_ref() == b"Relationship"
            {
                if let (Some(id_value), Some(type_value), Some(target_value)) = (
                    get_attribute(e, b"Id"),
                    get_attribute(e, b"Type"),
                    get_attribute(e, b"Target"),
                ) {
                    let target_value = target_value
                        .strip_prefix("/xl/")
                        .map(|t| t.to_owned())
                        .unwrap_or(target_value);
                    if type_value == PIVOT_CACHE_DEF_NS {
                        spreadsheet.update_pivot_caches(id_value, target_value);
                    } else {
                        result.push((id_value, type_value, target_value));
                    }
                }
            }
        },
        Event::Eof => break,
    );

    Ok(result)
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

    use super::*;

    fn relationships(xml: &str) -> Vec<(String, String, String)> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file(PKG_WORKBOOK_RELS, SimpleFileOptions::default())
            .unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
        let mut archive = ZipArchive::new(zip.finish().unwrap()).unwrap();
        read(&mut archive, &mut Spreadsheet::default()).unwrap()
    }

    #[test]
    fn relationship_namespace_accepts_paired_workbook_links() {
        let xml = format!(
            r#"<Relationships xmlns="{REL_NS}" xmlns:p="{REL_NS}">
            <p:Relationship Id="rId1" Type="worksheet" Target="/xl/worksheets/sheet1.xml"></p:Relationship>
            <Relationship Id="rId2" Type="worksheet" Target="worksheets/sheet2.xml"></Relationship>
            </Relationships>"#
        );
        let rows = relationships(&xml);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].2, "worksheets/sheet1.xml");
        assert_eq!(rows[1].2, "worksheets/sheet2.xml");
    }

    #[test]
    fn relationship_namespace_resolves_the_workbook_prefix_in_scope() {
        let xml = format!(
            r#"<p:Relationships xmlns:p="{REL_NS}">
            <p:Relationship xmlns:p="urn:other" Id="wrong1" Type="worksheet" Target="1.xml"/>
            <Relationship xmlns="urn:other" Id="wrong2" Type="worksheet" Target="2.xml"/>
            <p:Relationship Id="rId3" Type="worksheet" Target="/xl/worksheets/sheet3.xml"/>
            <Relationship xmlns="{REL_NS}" Id="rId4" Type="worksheet" Target="worksheets/sheet4.xml"/>
            </p:Relationships>"#
        );
        let rows = relationships(&xml);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].0, "rId3");
        assert_eq!(rows[1].0, "rId4");
    }

    #[test]
    fn relationship_namespace_skips_incomplete_entries() {
        let xml = format!(
            r#"<Relationships xmlns="{REL_NS}" xmlns:p="{REL_NS}">
            <Relationship Type="worksheet" Target="1.xml"/>
            <p:Relationship Id="rId2" Target="2.xml"></p:Relationship>
            <Relationship Id="rId3" Type="worksheet"/>
            <p:Relationship Id="rId4" Type="worksheet" Target="4.xml"/>
            </Relationships>"#
        );
        let rows = relationships(&xml);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0, "rId4");
    }
}
