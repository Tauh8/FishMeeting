//! A small WordprocessingML writer. All dependencies and fonts referenced by
//! the document are standard Word features. There are no external relationships.
use super::*;
use std::{fmt::Write as _, io::Seek};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const TYPES: &str = r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Default Extension="jpg" ContentType="image/jpeg"/>
<Default Extension="png" ContentType="image/png"/>
<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
<Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/>
</Types>"#;

const STYLES: &str = include_str!("styles.xml");

fn run(xml: &mut String, s: &str, props: &str) {
    xml.push_str("<w:r>");
    if !props.is_empty() {
        let _ = write!(xml, "<w:rPr>{props}</w:rPr>");
    }
    xml.push_str(r#"<w:t xml:space="preserve">"#);
    for c in s.chars() {
        match c {
            '&' => xml.push_str("&amp;"),
            '<' => xml.push_str("&lt;"),
            '>' => xml.push_str("&gt;"),
            '\n' => xml.push_str(r#"</w:t><w:br/><w:t xml:space="preserve">"#),
            '\t' => xml.push_str(r#"</w:t><w:tab/><w:t xml:space="preserve">"#),
            '\0'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => (),
            c => xml.push(c),
        }
    }
    xml.push_str("</w:t></w:r>");
}

fn para(xml: &mut String, style: &str, s: &str) {
    let _ = write!(xml, r#"<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr>"#);
    run(xml, s, "");
    xml.push_str("</w:p>");
}

fn picture(xml: &mut String, id: usize, f: &Figure) {
    // EMUs. Keep the original aspect ratio, also for tall shared documents.
    let scale = (6.25 * 914400. / f.width as f64).min(3.6 * 914400. / f.height as f64);
    let cx = (f.width as f64 * scale).round() as u64;
    let cy = (f.height as f64 * scale).round() as u64;
    let _ = write!(
        xml,
        r#"<w:p><w:pPr><w:pStyle w:val="Figure"/></w:pPr>
<w:r><w:drawing><wp:inline>
<wp:extent cx="{cx}" cy="{cy}"/><wp:docPr id="{id}" name="会议画面 {id}"/>
<wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect="1"/></wp:cNvGraphicFramePr>
<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">
<pic:pic><pic:nvPicPr><pic:cNvPr id="{id}" name="会议画面 {id}"/><pic:cNvPicPr/></pic:nvPicPr>
<pic:blipFill><a:blip r:embed="image{id}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>
<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>
<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr>
</pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#
    );
    para(xml, "Caption", &f.caption);
}

fn body(doc: &Document<'_>) -> String {
    let mut xml = format!(
        r#"<w:document xmlns:w="{W}" xmlns:r="{REL}"
xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"
xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><w:body>"#
    );
    para(&mut xml, "Title", doc.title);
    para(&mut xml, "Metadata", &doc.meta);
    let secondary = r#"<w:color w:val="526886"/><w:sz w:val="20"/>"#;
    for block in &doc.blocks {
        match block {
            Block::Heading(title) => para(&mut xml, "Heading1", title),
            Block::Point { text, lead, time } => {
                xml.push_str("<w:p><w:pPr>");
                if *lead {
                    xml.push_str("<w:keepNext/>");
                }
                xml.push_str("</w:pPr>");
                run(&mut xml, text, if *lead { "<w:b/>" } else { "" });
                if let Some(t) = time {
                    run(&mut xml, &format!("　{t}"), secondary);
                }
                xml.push_str("</w:p>");
            }
            Block::Figure(i) => picture(&mut xml, i + 1, &doc.figures[*i]),
            Block::Detail(s) => para(&mut xml, "Detail", s),
            Block::Task { done, text } => {
                let prefix = if *done { "已完成" } else { "待办" };
                para(&mut xml, "Normal", &format!("{prefix}　{text}"));
            }
            Block::Speech {
                speaker,
                time,
                text,
            } => {
                xml.push_str("<w:p>");
                run(&mut xml, &format!("{time}　"), secondary);
                run(
                    &mut xml,
                    &format!("{speaker}　"),
                    r#"<w:b/><w:color w:val="2059AC"/>"#,
                );
                run(&mut xml, text, "");
                xml.push_str("</w:p>");
            }
        }
    }
    xml.push_str(r#"<w:sectPr><w:footerReference w:type="default" r:id="footer"/>
<w:pgSz w:w="11906" w:h="16838"/>
<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>
</w:sectPr></w:body></w:document>"#);
    xml
}

pub(super) fn write(doc: &Document<'_>, file: impl Write + Seek) -> Result<()> {
    let mut zip = ZipWriter::new(file);
    let mut rels = format!(
        r#"<Relationships xmlns="{PACKAGE}">
<Relationship Id="styles" Type="{REL}/styles" Target="styles.xml"/>
<Relationship Id="footer" Type="{REL}/footer" Target="footer1.xml"/>"#
    );
    for (i, f) in doc.figures.iter().enumerate() {
        let id = i + 1;
        let media = format!("media/image{id}.{}", f.ext);
        write!(
            rels,
            r#"<Relationship Id="image{id}" Type="{REL}/image" Target="{media}"/>"#
        )?;
        zip.start_file(
            format!("word/{media}"),
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
        )?;
        zip.write_all(&f.bytes)?;
    }
    rels.push_str("</Relationships>");
    let root = format!(
        r#"<Relationships xmlns="{PACKAGE}"><Relationship Id="doc" Type="{REL}/officeDocument" Target="word/document.xml"/></Relationships>"#
    );
    let footer = format!(
        r#"<w:ftr xmlns:w="{W}"><w:p><w:pPr><w:pStyle w:val="Footer"/></w:pPr><w:fldSimple w:instr=" PAGE "><w:r><w:t>1</w:t></w:r></w:fldSimple></w:p></w:ftr>"#
    );
    for (name, xml) in [
        ("[Content_Types].xml", TYPES),
        ("_rels/.rels", &root),
        ("word/document.xml", &body(doc)),
        ("word/styles.xml", STYLES),
        ("word/footer1.xml", &footer),
        ("word/_rels/document.xml.rels", &rels),
    ] {
        zip.start_file(
            name,
            SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
        )?;
        zip.write_all(xml.as_bytes())?;
    }
    zip.finish()?;
    Ok(())
}
