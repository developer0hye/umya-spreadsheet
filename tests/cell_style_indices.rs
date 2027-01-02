//! A reader may need the default cell format when no cell names it explicitly.
use std::io::{self, Cursor, Write};

use umya_spreadsheet::{reader, writer};
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

fn workbook() -> Vec<u8> {
    let mut source = Vec::new();
    writer::xlsx::write_writer(&umya_spreadsheet::new_file(), &mut source).unwrap();

    // Give format zero a different font from the one used by its base style.
    let mut input = ZipArchive::new(Cursor::new(source)).unwrap();
    let mut output = ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..input.len() {
        let mut part = input.by_index(i).unwrap();
        let name = part.name().unwrap().to_string();
        output
            .start_file(name.as_str(), SimpleFileOptions::default())
            .unwrap();
        match name.as_str() {
            "xl/styles.xml" => output.write_all(br#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
                <fonts count="2"><font><i/><name val="Arial"/></font><font><b/><name val="Calibri"/></font></fonts>
                <cellStyleXfs count="1"><xf fontId="0"/></cellStyleXfs>
                <cellXfs count="2"><xf fontId="1" xfId="0"/><xf fontId="0" xfId="0"/></cellXfs>
            </styleSheet>"#).unwrap(),
            "xl/worksheets/sheet1.xml" => output.write_all(br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
                <sheetData><row r="1"><c r="A1"><v>12</v></c></row>
                <row r="2"><c r="A2" s="1"><v>24</v></c></row></sheetData>
            </worksheet>"#).unwrap(),
            _ => {
                io::copy(&mut part, &mut output).unwrap();
            }
        }
    }
    output.finish().unwrap().into_inner()
}

#[test]
fn lookup_uses_cell_formats_even_before_deserializing_sheets() {
    let bytes = workbook();
    for eager in [false, true] {
        let mut book = reader::xlsx::read_reader(Cursor::new(&bytes), eager).unwrap();
        let default = book.get_cell_style_by_index(0).unwrap().get_font().unwrap();
        assert_eq!(default.get_name(), "Calibri");
        assert!(*default.get_bold());
        assert!(!*default.get_italic());
        assert!(book.get_cell_style_by_index(2).is_none());
        assert!(book.get_cell_style_by_index(usize::MAX).is_none());

        book.read_sheet_collection();
        let sheet = book.get_sheet(&0).unwrap();
        assert!(sheet.get_style("A1").get_font().is_none());
        assert_eq!(book.get_cell_style_by_index(1), Some(sheet.get_style("A2")));
        assert!(*sheet.get_style("A2").get_font().unwrap().get_italic());
    }
}

#[test]
fn editing_a_cell_does_not_change_the_imported_format() {
    let mut book = reader::xlsx::read_reader(Cursor::new(workbook()), true).unwrap();
    let sheet = book.get_sheet_mut(&0).unwrap();
    sheet.get_style_mut("A2").get_font_mut().set_italic(false);
    assert!(!*sheet.get_style("A2").get_font().unwrap().get_italic());
    let original = book.get_cell_style_by_index(1).unwrap().get_font().unwrap();
    assert!(*original.get_italic());
}
