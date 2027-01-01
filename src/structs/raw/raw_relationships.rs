use crate::helper::const_str::*;
use crate::reader::driver::*;
use crate::structs::raw::RawRelationship;
use crate::structs::StringValue;
use crate::structs::WriterManager;
use crate::structs::XlsxError;
use crate::writer::driver::*;
use quick_xml::events::{BytesDecl, Event};
use quick_xml::Writer;
use quick_xml::{
    name::{Namespace, ResolveResult},
    NsReader,
};
use std::io;
use std::io::Read;
use thin_vec::ThinVec;

#[derive(Clone, Debug, Default)]
pub(crate) struct RawRelationships {
    file_target: StringValue,
    relationship_list: ThinVec<RawRelationship>,
}

impl RawRelationships {
    #[inline]
    pub(crate) fn _get_file_name(&self) -> String {
        let v: Vec<&str> = self.get_file_target().split('/').collect();
        let object_name = v.last().unwrap();
        object_name.to_string()
    }

    #[inline]
    pub(crate) fn get_file_target(&self) -> &str {
        self.file_target.get_value_str()
    }

    #[inline]
    pub(crate) fn set_file_target<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.file_target.set_value(value);
        self
    }

    #[inline]
    pub(crate) fn get_relationship_list(&self) -> &[RawRelationship] {
        &self.relationship_list
    }

    #[inline]
    pub(crate) fn _get_relationship_list_mut(&mut self) -> &mut ThinVec<RawRelationship> {
        &mut self.relationship_list
    }

    pub(crate) fn get_relationship_by_rid(&self, r_id: &str) -> &RawRelationship {
        self.get_relationship_list()
            .iter()
            .find(|relationship| relationship.get_id() == r_id)
            .expect(&format!("Not found relationship with ID: {}.", r_id))
    }

    #[inline]
    pub(crate) fn add_relationship_list(&mut self, value: RawRelationship) -> &mut Self {
        self.relationship_list.push(value);
        self
    }

    pub(crate) fn set_attributes<R: io::Read + io::Seek>(
        &mut self,
        arv: &mut zip::read::ZipArchive<R>,
        base_path: &str,
        target: &str,
    ) -> bool {
        let data = {
            let path_str = join_paths(base_path, target);
            let file_path = match zip_by_name(arv, &path_str) {
                Ok(v) => v,
                Err(_) => {
                    return false;
                }
            };
            self.set_file_target(path_str);
            let mut r = io::BufReader::new(file_path);
            let mut buf = Vec::new();
            r.read_to_end(&mut buf).unwrap();
            std::io::Cursor::new(buf)
        };
        let mut reader = NsReader::from_reader(data);
        reader.config_mut().trim_text(true);

        xml_read_loop!(
            reader,
            Event::Start(ref e) | Event::Empty(ref e) => {
                let (namespace, local_name) = reader.resolver().resolve_element(e.name());
                if namespace == ResolveResult::Bound(Namespace(REL_NS.as_bytes()))
                    && local_name.as_ref() == b"Relationship"
                {
                    if let Some(obj) = RawRelationship::from_element(e, arv, base_path) {
                        self.add_relationship_list(obj);
                    }
                }
            },
            Event::Eof => break
        );

        true
    }

    pub(crate) fn write_to<W: io::Seek + io::Write>(
        &self,
        writer_mng: &mut WriterManager<W>,
        ather_target: Option<&str>,
    ) -> Result<(), XlsxError> {
        if self.get_relationship_list().is_empty() {
            return Ok(());
        }

        let mut writer = Writer::new(io::Cursor::new(Vec::new()));
        // XML header
        writer.write_event(Event::Decl(BytesDecl::new(
            "1.0",
            Some("UTF-8"),
            Some("yes"),
        )));
        write_new_line(&mut writer);

        // relationships
        write_start_tag(&mut writer, "Relationships", vec![("xmlns", REL_NS)], false);

        for relationship in self.get_relationship_list() {
            relationship.write_to(&mut writer);
        }

        write_end_tag(&mut writer, "Relationships");

        let target = match ather_target {
            Some(v) => v,
            None => self.get_file_target(),
        };
        writer_mng.add_writer(target, writer)?;

        for relationship in self.get_relationship_list() {
            relationship.write_to_bin(writer_mng)?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

    use super::*;
    use crate::helper::const_str::HYPERLINK_NS;

    fn sheet_relationships(xml: &str) -> RawRelationships {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file(
            "xl/worksheets/_rels/sheet1.xml.rels",
            SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
        let mut archive = ZipArchive::new(zip.finish().unwrap()).unwrap();
        let mut relationships = RawRelationships::default();
        assert!(relationships.set_attributes(
            &mut archive,
            "xl/worksheets",
            "_rels/sheet1.xml.rels"
        ));
        relationships
    }

    #[test]
    fn relationship_namespace_accepts_prefixed_and_paired_sheet_links() {
        let xml = format!(
            r#"<Relationships xmlns="{REL_NS}" xmlns:pkg="{REL_NS}">
            <pkg:Relationship Id="rId1" Type="{HYPERLINK_NS}" TargetMode="External" Target="https://example.org/a"/>
            <Relationship Id="rId2" Type="{HYPERLINK_NS}" TargetMode="External" Target="https://example.org/b"></Relationship>
            <pkg:Relationship Id="rId3" Type="{HYPERLINK_NS}" TargetMode="External" Target="https://example.org/c"></pkg:Relationship>
            </Relationships>"#
        );
        let rels = sheet_relationships(&xml);
        assert_eq!(rels.get_relationship_list().len(), 3);
        assert_eq!(
            rels.get_relationship_by_rid("rId1").get_target(),
            "https://example.org/a"
        );
        assert_eq!(
            rels.get_relationship_by_rid("rId2").get_target(),
            "https://example.org/b"
        );
        assert_eq!(
            rels.get_relationship_by_rid("rId3").get_target(),
            "https://example.org/c"
        );
    }

    #[test]
    fn relationship_namespace_obeys_sheet_link_scope() {
        let xml = format!(
            r#"<Relationships xmlns="{REL_NS}" xmlns:p="{REL_NS}">
            <Relationship xmlns="urn:other" Id="foreign" Type="{HYPERLINK_NS}" TargetMode="External" Target="a"/>
            <p:Relationship xmlns:p="urn:other" Id="shadow" Type="{HYPERLINK_NS}" TargetMode="External" Target="b"/>
            <p:Relationship Id="rId1" Type="{HYPERLINK_NS}" TargetMode="External" Target="https://example.org/"/>
            <Relationship Id="rId2" Type="{HYPERLINK_NS}" TargetMode="External" Target="https://example.org/"/>
            </Relationships>"#
        );
        let rels = sheet_relationships(&xml);
        let ids: Vec<_> = rels
            .get_relationship_list()
            .iter()
            .map(RawRelationship::get_id)
            .collect();
        assert_eq!(ids, ["rId1", "rId2"]);
    }

    #[test]
    fn relationship_namespace_skips_incomplete_sheet_links() {
        let xml = format!(
            r#"<Relationships xmlns="{REL_NS}" xmlns:p="{REL_NS}">
            <p:Relationship Id="rId1" Type="{HYPERLINK_NS}" TargetMode="External"></p:Relationship>
            <Relationship Type="{HYPERLINK_NS}" TargetMode="External" Target="a"/>
            <p:Relationship Id="rId3" TargetMode="External" Target="b"/>
            <Relationship Id="rId4" Type="{HYPERLINK_NS}" TargetMode="External" Target="c"/>
            </Relationships>"#
        );
        let rels = sheet_relationships(&xml);
        assert_eq!(rels.get_relationship_list().len(), 1);
        assert_eq!(rels.get_relationship_list()[0].get_id(), "rId4");
    }
}
