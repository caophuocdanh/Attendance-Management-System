use anyhow::Result;
use chrono::Local;
use shared_types::{AttendanceReportSummaryDto, DailyTimesheetDto, MonthlyMatrixReportDto};
use std::io::{Cursor, Write};
use zip::{write::SimpleFileOptions, ZipWriter};

#[derive(Debug, Clone, Default)]
pub struct ReportExportMeta {
    pub company_name: String,
    pub company_address: String,
    pub period_label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ColAlign {
    Left,
    Center,
    Int,
    Decimal,
}

#[derive(Debug, Clone)]
struct ColumnDef {
    header: String,
    min_width: f64,
    align: ColAlign,
    sum_in_total: bool,
}

#[derive(Debug, Clone)]
enum CellValue {
    Text(String),
    Int(i64),
    Decimal(f64),
}

/// Bộ xuất báo cáo chấm công dạng CSV (UTF-8 BOM, mở trực tiếp bằng Excel).
pub fn export_attendance_report_csv(summary: &AttendanceReportSummaryDto) -> Vec<u8> {
    let mut csv = String::from(
        "\u{FEFF}Mã NV,Enroll ID,Họ tên,Tên trên MCC,Phòng ban,Số ngày công,Công quy đổi,Tổng lượt chấm,Đi muộn (ngày),Về sớm (ngày),Giờ làm (h),OT thường (h),OT cuối tuần (h),OT lễ (h),OT quy đổi (h),Vắng,Nghỉ phép,Thiếu giờ ra,Từ ngày chấm,Đến ngày chấm\r\n",
    );
    for r in &summary.rows {
        csv.push_str(&format!(
            "\"{}\",{},\"{}\",\"{}\",\"{}\",{},{:.2},{},{},{},{:.2},{:.2},{:.2},{:.2},{:.2},{},{},{},\"{}\",\"{}\"\r\n",
            r.employee_code.replace('"', "\"\""),
            r.enroll_id,
            r.full_name.replace('"', "\"\""),
            r.mcc_name.as_deref().unwrap_or("").replace('"', "\"\""),
            r.department_name.as_deref().unwrap_or("").replace('"', "\"\""),
            r.worked_days,
            r.work_units,
            r.total_punches,
            r.late_days,
            r.early_leave_days,
            r.estimated_hours,
            r.ot_normal_hours,
            r.ot_weekend_hours,
            r.ot_holiday_hours,
            r.ot_weighted_hours,
            r.absent_days,
            r.leave_days,
            r.missing_out_days,
            r.first_punch_date.as_deref().unwrap_or(""),
            r.last_punch_date.as_deref().unwrap_or("")
        ));
    }
    csv.into_bytes()
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn col_letters(mut idx_1based: u32) -> String {
    let mut out = String::new();
    while idx_1based > 0 {
        let rem = (idx_1based - 1) % 26;
        out.insert(0, (b'A' + rem as u8) as char);
        idx_1based = (idx_1based - 1) / 26;
    }
    out
}

fn format_status_vi(status: &str) -> &'static str {
    match status {
        "ok" => "Đủ công",
        "late" => "Đi muộn / Về sớm",
        "missing_out" => "Thiếu giờ ra",
        "absent" => "Vắng mặt",
        "leave" => "Nghỉ phép",
        "holiday" => "Ngày lễ",
        _ => "Khác",
    }
}

fn data_style_id(align: ColAlign, odd_row: bool) -> u32 {
    match (align, odd_row) {
        (ColAlign::Left, false) => 5,
        (ColAlign::Center, false) => 6,
        (ColAlign::Int, false) => 7,
        (ColAlign::Decimal, false) => 8,
        (ColAlign::Left, true) => 9,
        (ColAlign::Center, true) => 10,
        (ColAlign::Int, true) => 11,
        (ColAlign::Decimal, true) => 12,
    }
}

fn build_formatted_worksheet_xml(
    meta: &ReportExportMeta,
    title: &str,
    columns: &[ColumnDef],
    rows: &[Vec<CellValue>],
    include_total_row: bool,
    tab_selected: bool,
) -> String {
    let col_count = columns.len().max(1);
    let last_col = col_letters(col_count as u32);
    let exported_str = Local::now().format("%d/%m/%Y %H:%M").to_string();

    // Calculate column widths based on header + cell content
    let mut widths: Vec<f64> = columns
        .iter()
        .map(|c| (c.header.chars().count() as f64 + 4.0).max(c.min_width))
        .collect();
    for row in rows {
        for (c_idx, val) in row.iter().enumerate() {
            if let Some(w) = widths.get_mut(c_idx) {
                let len = match val {
                    CellValue::Text(s) => s.chars().count() as f64 + 3.0,
                    CellValue::Int(v) => v.to_string().len() as f64 + 4.0,
                    CellValue::Decimal(v) => format!("{:.2}", v).len() as f64 + 4.0,
                };
                if len > *w {
                    *w = len.min(42.0);
                }
            }
        }
    }

    let mut sheet = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
    );

    // Freeze rows 1..5 (banner + table header)
    sheet.push_str(&format!(
        r#"<sheetViews><sheetView{} workbookViewId="0"><pane ySplit="5" topLeftCell="A6" activePane="bottomLeft" state="frozen"/></sheetView></sheetViews>"#,
        if tab_selected { r#" tabSelected="1""# } else { "" }
    ));

    // Column widths
    sheet.push_str("<cols>");
    for (idx, w) in widths.iter().enumerate() {
        let c = idx + 1;
        sheet.push_str(&format!(
            r#"<col min="{}" max="{}" width="{:.2}" customWidth="1"/>"#,
            c, c, w
        ));
    }
    sheet.push_str("</cols>");

    sheet.push_str("<sheetData>");

    // Row 1: Company name + address
    let company_line = if meta.company_address.trim().is_empty() {
        meta.company_name.clone()
    } else {
        format!("{} — {}", meta.company_name, meta.company_address)
    };
    sheet.push_str(&format!(
        r#"<row r="1" ht="20" customHeight="1"><c r="A1" t="inlineStr" s="1"><is><t>{}</t></is></c></row>"#,
        xml_escape(&company_line)
    ));

    // Row 2: Report title
    sheet.push_str(&format!(
        r#"<row r="2" ht="26" customHeight="1"><c r="A2" t="inlineStr" s="2"><is><t>{}</t></is></c></row>"#,
        xml_escape(title)
    ));

    // Row 3: Period + export timestamp
    let period_line = format!("{}  |  Ngày xuất: {}", meta.period_label, exported_str);
    sheet.push_str(&format!(
        r#"<row r="3" ht="18" customHeight="1"><c r="A3" t="inlineStr" s="3"><is><t>{}</t></is></c></row>"#,
        xml_escape(&period_line)
    ));

    // Row 4: Spacer
    sheet.push_str(r#"<row r="4" ht="8" customHeight="1"/>"#);

    // Row 5: Table header
    sheet.push_str(r#"<row r="5" ht="28" customHeight="1">"#);
    for (idx, col) in columns.iter().enumerate() {
        let cell_ref = format!("{}5", col_letters((idx + 1) as u32));
        sheet.push_str(&format!(
            r#"<c r="{}" t="inlineStr" s="4"><is><t>{}</t></is></c>"#,
            cell_ref,
            xml_escape(&col.header)
        ));
    }
    sheet.push_str("</row>");

    // Data rows starting at row 6
    let mut col_sums = vec![0.0f64; col_count];
    for (r_idx, cells) in rows.iter().enumerate() {
        let row_num = r_idx + 6;
        let odd_row = r_idx % 2 == 1;
        sheet.push_str(&format!(r#"<row r="{}" ht="20" customHeight="1">"#, row_num));
        for (c_idx, val) in cells.iter().enumerate() {
            let align = columns.get(c_idx).map(|c| c.align).unwrap_or(ColAlign::Left);
            let style = data_style_id(align, odd_row);
            let cell_ref = format!("{}{}", col_letters((c_idx + 1) as u32), row_num);
            match val {
                CellValue::Text(s) => {
                    sheet.push_str(&format!(
                        r#"<c r="{}" t="inlineStr" s="{}"><is><t>{}</t></is></c>"#,
                        cell_ref,
                        style,
                        xml_escape(s)
                    ));
                }
                CellValue::Int(v) => {
                    col_sums[c_idx] += *v as f64;
                    sheet.push_str(&format!(
                        r#"<c r="{}" s="{}"><v>{}</v></c>"#,
                        cell_ref, style, v
                    ));
                }
                CellValue::Decimal(v) => {
                    col_sums[c_idx] += *v;
                    sheet.push_str(&format!(
                        r#"<c r="{}" s="{}"><v>{:.2}</v></c>"#,
                        cell_ref, style, v
                    ));
                }
            }
        }
        sheet.push_str("</row>");
    }

    let mut cur_row = rows.len() + 6;
    if include_total_row && !rows.is_empty() {
        sheet.push_str(&format!(r#"<row r="{}" ht="22" customHeight="1">"#, cur_row));
        for (c_idx, col) in columns.iter().enumerate() {
            let cell_ref = format!("{}{}", col_letters((c_idx + 1) as u32), cur_row);
            if c_idx == 0 {
                sheet.push_str(&format!(
                    r#"<c r="{}" t="inlineStr" s="13"><is><t>TỔNG CỘNG ({} dòng)</t></is></c>"#,
                    cell_ref,
                    rows.len()
                ));
            } else if col.sum_in_total {
                match col.align {
                    ColAlign::Int => {
                        sheet.push_str(&format!(
                            r#"<c r="{}" s="14"><v>{}</v></c>"#,
                            cell_ref,
                            col_sums[c_idx].round() as i64
                        ));
                    }
                    _ => {
                        sheet.push_str(&format!(
                            r#"<c r="{}" s="15"><v>{:.2}</v></c>"#,
                            cell_ref, col_sums[c_idx]
                        ));
                    }
                }
            } else {
                sheet.push_str(&format!(r#"<c r="{}" t="inlineStr" s="13"><is><t></t></is></c>"#, cell_ref));
            }
        }
        sheet.push_str("</row>");
        cur_row += 1;
    }

    // Signature block
    let sig_title_row = cur_row + 1;
    let sig_note_row = cur_row + 2;
    let c1 = col_letters(1);
    let c2 = col_letters(((col_count / 3).max(2)) as u32);
    let c3 = col_letters((((col_count * 2) / 3).max(3).min(col_count)) as u32);
    sheet.push_str(&format!(
        r#"<row r="{}" ht="18" customHeight="1"><c r="{}{}" t="inlineStr" s="16"><is><t>Người lập biểu</t></is></c><c r="{}{}" t="inlineStr" s="16"><is><t>Trưởng bộ phận</t></is></c><c r="{}{}" t="inlineStr" s="16"><is><t>Giám đốc</t></is></c></row>"#,
        sig_title_row, c1, sig_title_row, c2, sig_title_row, c3, sig_title_row
    ));
    sheet.push_str(&format!(
        r#"<row r="{}" ht="16" customHeight="1"><c r="{}{}" t="inlineStr" s="17"><is><t>(Ký, họ tên)</t></is></c><c r="{}{}" t="inlineStr" s="17"><is><t>(Ký, họ tên)</t></is></c><c r="{}{}" t="inlineStr" s="17"><is><t>(Ký, đóng dấu)</t></is></c></row>"#,
        sig_note_row, c1, sig_note_row, c2, sig_note_row, c3, sig_note_row
    ));

    sheet.push_str("</sheetData>");

    // Merge banner rows A1..last_col, A2..last_col, A3..last_col
    sheet.push_str(&format!(
        r#"<mergeCells count="3"><mergeCell ref="A1:{0}1"/><mergeCell ref="A2:{0}2"/><mergeCell ref="A3:{0}3"/></mergeCells>"#,
        last_col
    ));

    sheet.push_str(
        r#"<pageMargins left="0.4" right="0.4" top="0.5" bottom="0.5" header="0.2" footer="0.2"/>"#,
    );
    sheet.push_str(
        r#"<pageSetup paperSize="9" orientation="landscape" fitToWidth="1" fitToHeight="0"/>"#,
    );
    sheet.push_str("</worksheet>");
    sheet
}

/// Xuất bảng chấm công ma trận tháng (1..31 ngày) ra file Excel `.xlsx`.
pub fn export_monthly_matrix_xlsx(report: &MonthlyMatrixReportDto) -> Result<Vec<u8>> {
    let empty_summary = AttendanceReportSummaryDto {
        date_from: format!("{}-01", report.year_month),
        date_to: format!("{}-{:02}", report.year_month, report.days_in_month),
        total_employees: 0,
        total_worked_days: 0,
        total_punches: 0,
        total_late_days: 0,
        total_estimated_hours: 0.0,
        rows: Vec::new(),
    };
    export_monthly_matrix_3sheet_xlsx(report, &empty_summary, &[])
}

/// Xuất bảng chấm công Excel `.xlsx` chuẩn báo cáo (giữ tương thích chữ ký cũ).
pub fn export_monthly_matrix_3sheet_xlsx(
    report: &MonthlyMatrixReportDto,
    summary: &AttendanceReportSummaryDto,
    daily_rows: &[DailyTimesheetDto],
) -> Result<Vec<u8>> {
    let meta = ReportExportMeta {
        company_name: "PHẦN MỀM CHẤM CÔNG".to_string(),
        company_address: String::new(),
        period_label: format!("Kỳ chấm công: Tháng {} ({} → {})", report.year_month, summary.date_from, summary.date_to),
    };
    export_monthly_matrix_xlsx_with_meta(report, summary, daily_rows, &meta)
}

/// Xuất bảng chấm công Excel `.xlsx` gồm 4 sheet chuẩn báo cáo:
/// `MaTran_Thang`, `TongHop_Cong_OT`, `ChiTiet_VaoRa`, `ViPham_BatThuong`.
pub fn export_monthly_matrix_xlsx_with_meta(
    report: &MonthlyMatrixReportDto,
    summary: &AttendanceReportSummaryDto,
    daily_rows: &[DailyTimesheetDto],
    meta: &ReportExportMeta,
) -> Result<Vec<u8>> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut buf);
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

        zip.start_file("[Content_Types].xml", opts)?;
        zip.write_all(
            br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
  <Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
  <Override PartName="/xl/worksheets/sheet2.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
  <Override PartName="/xl/worksheets/sheet3.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
  <Override PartName="/xl/worksheets/sheet4.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
  <Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>
</Types>"#,
        )?;

        zip.start_file("_rels/.rels", opts)?;
        zip.write_all(
            br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#,
        )?;

        zip.start_file("xl/_rels/workbook.xml.rels", opts)?;
        zip.write_all(
            br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet2.xml"/>
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet3.xml"/>
  <Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet4.xml"/>
  <Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
</Relationships>"#,
        )?;

        zip.start_file("xl/workbook.xml", opts)?;
        zip.write_all(
            br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets>
    <sheet name="MaTran_Thang" sheetId="1" r:id="rId1"/>
    <sheet name="TongHop_Cong_OT" sheetId="2" r:id="rId2"/>
    <sheet name="ChiTiet_VaoRa" sheetId="3" r:id="rId3"/>
    <sheet name="ViPham_BatThuong" sheetId="4" r:id="rId4"/>
  </sheets>
</workbook>"#,
        )?;

        zip.start_file("xl/styles.xml", opts)?;
        zip.write_all(
            br##"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <numFmts count="2">
    <numFmt numFmtId="164" formatCode="#,##0"/>
    <numFmt numFmtId="165" formatCode="0.00"/>
  </numFmts>
  <fonts count="7">
    <font><sz val="10"/><name val="Calibri"/></font>
    <font><b/><sz val="10"/><color rgb="FF1E3A8A"/><name val="Calibri"/></font>
    <font><b/><sz val="14"/><color rgb="FF0F172A"/><name val="Calibri"/></font>
    <font><i/><sz val="10"/><color rgb="FF475569"/><name val="Calibri"/></font>
    <font><b/><sz val="10"/><color rgb="FFFFFFFF"/><name val="Calibri"/></font>
    <font><b/><sz val="10"/><color rgb="FF0F172A"/><name val="Calibri"/></font>
    <font><i/><sz val="9"/><color rgb="FF64748B"/><name val="Calibri"/></font>
  </fonts>
  <fills count="5">
    <fill><patternFill patternType="none"/></fill>
    <fill><patternFill patternType="gray125"/></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FF1E3A8A"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFF8FAFC"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFEFF6FF"/></patternFill></fill>
  </fills>
  <borders count="3">
    <border><left/><right/><top/><bottom/><diagonal/></border>
    <border>
      <left style="thin"><color rgb="FFCBD5E1"/></left>
      <right style="thin"><color rgb="FFCBD5E1"/></right>
      <top style="thin"><color rgb="FFCBD5E1"/></top>
      <bottom style="thin"><color rgb="FFCBD5E1"/></bottom>
    </border>
    <border>
      <left style="thin"><color rgb="FF94A3B8"/></left>
      <right style="thin"><color rgb="FF94A3B8"/></right>
      <top style="medium"><color rgb="FF1E3A8A"/></top>
      <bottom style="double"><color rgb="FF1E3A8A"/></bottom>
    </border>
  </borders>
  <cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>
  <cellXfs count="18">
    <xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>
    <xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1" applyAlignment="1"><alignment horizontal="left" vertical="center"/></xf>
    <xf numFmtId="0" fontId="2" fillId="0" borderId="0" xfId="0" applyFont="1" applyAlignment="1"><alignment horizontal="center" vertical="center"/></xf>
    <xf numFmtId="0" fontId="3" fillId="0" borderId="0" xfId="0" applyFont="1" applyAlignment="1"><alignment horizontal="center" vertical="center"/></xf>
    <xf numFmtId="0" fontId="4" fillId="2" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="center" vertical="center" wrapText="1"/></xf>
    <xf numFmtId="0" fontId="0" fillId="0" borderId="1" xfId="0" applyFont="1" applyBorder="1" applyAlignment="1"><alignment horizontal="left" vertical="center"/></xf>
    <xf numFmtId="0" fontId="0" fillId="0" borderId="1" xfId="0" applyFont="1" applyBorder="1" applyAlignment="1"><alignment horizontal="center" vertical="center"/></xf>
    <xf numFmtId="164" fontId="0" fillId="0" borderId="1" xfId="0" applyNumberFormat="1" applyFont="1" applyBorder="1" applyAlignment="1"><alignment horizontal="right" vertical="center"/></xf>
    <xf numFmtId="165" fontId="0" fillId="0" borderId="1" xfId="0" applyNumberFormat="1" applyFont="1" applyBorder="1" applyAlignment="1"><alignment horizontal="right" vertical="center"/></xf>
    <xf numFmtId="0" fontId="0" fillId="3" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="left" vertical="center"/></xf>
    <xf numFmtId="0" fontId="0" fillId="3" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="center" vertical="center"/></xf>
    <xf numFmtId="164" fontId="0" fillId="3" borderId="1" xfId="0" applyNumberFormat="1" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="right" vertical="center"/></xf>
    <xf numFmtId="165" fontId="0" fillId="3" borderId="1" xfId="0" applyNumberFormat="1" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="right" vertical="center"/></xf>
    <xf numFmtId="0" fontId="5" fillId="4" borderId="2" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="center" vertical="center"/></xf>
    <xf numFmtId="164" fontId="5" fillId="4" borderId="2" xfId="0" applyNumberFormat="1" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="right" vertical="center"/></xf>
    <xf numFmtId="165" fontId="5" fillId="4" borderId="2" xfId="0" applyNumberFormat="1" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="right" vertical="center"/></xf>
    <xf numFmtId="0" fontId="5" fillId="0" borderId="0" xfId="0" applyFont="1" applyAlignment="1"><alignment horizontal="center" vertical="center"/></xf>
    <xf numFmtId="0" fontId="6" fillId="0" borderId="0" xfId="0" applyFont="1" applyAlignment="1"><alignment horizontal="center" vertical="center"/></xf>
  </cellXfs>
</styleSheet>"##,
        )?;

        // Sheet 1: MaTran_Thang
        let mut s1_cols = vec![
            ColumnDef { header: "STT".into(), min_width: 6.0, align: ColAlign::Center, sum_in_total: false },
            ColumnDef { header: "Mã NV".into(), min_width: 11.0, align: ColAlign::Center, sum_in_total: false },
            ColumnDef { header: "Enroll ID".into(), min_width: 10.0, align: ColAlign::Center, sum_in_total: false },
            ColumnDef { header: "Họ và tên".into(), min_width: 22.0, align: ColAlign::Left, sum_in_total: false },
            ColumnDef { header: "Tên MCC".into(), min_width: 15.0, align: ColAlign::Left, sum_in_total: false },
            ColumnDef { header: "Phòng ban".into(), min_width: 18.0, align: ColAlign::Left, sum_in_total: false },
        ];
        for d in 1..=report.days_in_month {
            s1_cols.push(ColumnDef {
                header: format!("{}", d),
                min_width: 5.5,
                align: ColAlign::Center,
                sum_in_total: false,
            });
        }
        s1_cols.push(ColumnDef { header: "Tổng công".into(), min_width: 12.0, align: ColAlign::Decimal, sum_in_total: true });
        s1_cols.push(ColumnDef { header: "Giờ OT".into(), min_width: 10.0, align: ColAlign::Decimal, sum_in_total: true });
        s1_cols.push(ColumnDef { header: "Đi muộn (p)".into(), min_width: 12.0, align: ColAlign::Int, sum_in_total: true });

        let s1_rows: Vec<Vec<CellValue>> = report
            .rows
            .iter()
            .enumerate()
            .map(|(idx, row)| {
                let mut cells = vec![
                    CellValue::Int((idx + 1) as i64),
                    CellValue::Text(row.employee_code.clone()),
                    CellValue::Int(row.enroll_id),
                    CellValue::Text(row.full_name.clone()),
                    CellValue::Text(row.mcc_name.clone().unwrap_or_default()),
                    CellValue::Text(row.department_name.clone().unwrap_or_default()),
                ];
                for d in 0..(report.days_in_month as usize) {
                    cells.push(CellValue::Text(row.days.get(d).cloned().unwrap_or_default()));
                }
                cells.push(CellValue::Decimal(row.total_work_units));
                cells.push(CellValue::Decimal(row.total_ot_hours));
                cells.push(CellValue::Int(row.total_late_minutes));
                cells
            })
            .collect();

        zip.start_file("xl/worksheets/sheet1.xml", opts)?;
        zip.write_all(
            build_formatted_worksheet_xml(
                meta,
                &format!("BẢNG CHẤM CÔNG CHI TIẾT THÁNG {}", report.year_month),
                &s1_cols,
                &s1_rows,
                true,
                true,
            )
            .as_bytes(),
        )?;

        // Sheet 2: TongHop_Cong_OT
        let s2_cols = vec![
            ColumnDef { header: "STT".into(), min_width: 6.0, align: ColAlign::Center, sum_in_total: false },
            ColumnDef { header: "Mã NV".into(), min_width: 11.0, align: ColAlign::Center, sum_in_total: false },
            ColumnDef { header: "Enroll ID".into(), min_width: 10.0, align: ColAlign::Center, sum_in_total: false },
            ColumnDef { header: "Họ và tên".into(), min_width: 22.0, align: ColAlign::Left, sum_in_total: false },
            ColumnDef { header: "Phòng ban".into(), min_width: 18.0, align: ColAlign::Left, sum_in_total: false },
            ColumnDef { header: "Ngày công".into(), min_width: 11.0, align: ColAlign::Int, sum_in_total: true },
            ColumnDef { header: "Công quy đổi".into(), min_width: 13.0, align: ColAlign::Decimal, sum_in_total: true },
            ColumnDef { header: "Giờ làm (h)".into(), min_width: 12.0, align: ColAlign::Decimal, sum_in_total: true },
            ColumnDef { header: "Đi muộn (ngày)".into(), min_width: 13.0, align: ColAlign::Int, sum_in_total: true },
            ColumnDef { header: "Về sớm (ngày)".into(), min_width: 13.0, align: ColAlign::Int, sum_in_total: true },
            ColumnDef { header: "Vắng".into(), min_width: 9.0, align: ColAlign::Int, sum_in_total: true },
            ColumnDef { header: "Nghỉ phép".into(), min_width: 10.0, align: ColAlign::Int, sum_in_total: true },
            ColumnDef { header: "Thiếu giờ ra".into(), min_width: 12.0, align: ColAlign::Int, sum_in_total: true },
            ColumnDef { header: "OT thường (h)".into(), min_width: 13.0, align: ColAlign::Decimal, sum_in_total: true },
            ColumnDef { header: "OT cuối tuần (h)".into(), min_width: 14.0, align: ColAlign::Decimal, sum_in_total: true },
            ColumnDef { header: "OT lễ (h)".into(), min_width: 11.0, align: ColAlign::Decimal, sum_in_total: true },
            ColumnDef { header: "OT quy đổi (h)".into(), min_width: 14.0, align: ColAlign::Decimal, sum_in_total: true },
        ];
        let s2_rows: Vec<Vec<CellValue>> = summary
            .rows
            .iter()
            .enumerate()
            .map(|(idx, r)| {
                vec![
                    CellValue::Int((idx + 1) as i64),
                    CellValue::Text(r.employee_code.clone()),
                    CellValue::Int(r.enroll_id),
                    CellValue::Text(r.full_name.clone()),
                    CellValue::Text(r.department_name.clone().unwrap_or_default()),
                    CellValue::Int(r.worked_days),
                    CellValue::Decimal(r.work_units),
                    CellValue::Decimal(r.estimated_hours),
                    CellValue::Int(r.late_days),
                    CellValue::Int(r.early_leave_days),
                    CellValue::Int(r.absent_days),
                    CellValue::Int(r.leave_days),
                    CellValue::Int(r.missing_out_days),
                    CellValue::Decimal(r.ot_normal_hours),
                    CellValue::Decimal(r.ot_weekend_hours),
                    CellValue::Decimal(r.ot_holiday_hours),
                    CellValue::Decimal(r.ot_weighted_hours),
                ]
            })
            .collect();
        zip.start_file("xl/worksheets/sheet2.xml", opts)?;
        zip.write_all(
            build_formatted_worksheet_xml(
                meta,
                &format!("BÁO CÁO TỔNG HỢP CÔNG & TĂNG CA (OT) — THÁNG {}", report.year_month),
                &s2_cols,
                &s2_rows,
                true,
                false,
            )
            .as_bytes(),
        )?;

        // Sheet 3: ChiTiet_VaoRa
        let s3_cols = vec![
            ColumnDef { header: "STT".into(), min_width: 6.0, align: ColAlign::Center, sum_in_total: false },
            ColumnDef { header: "Ngày".into(), min_width: 12.0, align: ColAlign::Center, sum_in_total: false },
            ColumnDef { header: "Mã NV".into(), min_width: 11.0, align: ColAlign::Center, sum_in_total: false },
            ColumnDef { header: "Họ và tên".into(), min_width: 22.0, align: ColAlign::Left, sum_in_total: false },
            ColumnDef { header: "Phòng ban".into(), min_width: 18.0, align: ColAlign::Left, sum_in_total: false },
            ColumnDef { header: "Ca làm việc".into(), min_width: 15.0, align: ColAlign::Left, sum_in_total: false },
            ColumnDef { header: "Giờ vào".into(), min_width: 11.0, align: ColAlign::Center, sum_in_total: false },
            ColumnDef { header: "Giờ ra".into(), min_width: 11.0, align: ColAlign::Center, sum_in_total: false },
            ColumnDef { header: "Ký hiệu".into(), min_width: 9.0, align: ColAlign::Center, sum_in_total: false },
            ColumnDef { header: "Công".into(), min_width: 9.0, align: ColAlign::Decimal, sum_in_total: true },
            ColumnDef { header: "Đi muộn (p)".into(), min_width: 12.0, align: ColAlign::Int, sum_in_total: true },
            ColumnDef { header: "Về sớm (p)".into(), min_width: 12.0, align: ColAlign::Int, sum_in_total: true },
            ColumnDef { header: "OT thường (p)".into(), min_width: 13.0, align: ColAlign::Int, sum_in_total: true },
            ColumnDef { header: "OT CT (p)".into(), min_width: 11.0, align: ColAlign::Int, sum_in_total: true },
            ColumnDef { header: "OT lễ (p)".into(), min_width: 11.0, align: ColAlign::Int, sum_in_total: true },
            ColumnDef { header: "Trạng thái".into(), min_width: 16.0, align: ColAlign::Center, sum_in_total: false },
        ];
        let s3_rows: Vec<Vec<CellValue>> = daily_rows
            .iter()
            .enumerate()
            .map(|(idx, d)| {
                vec![
                    CellValue::Int((idx + 1) as i64),
                    CellValue::Text(d.work_date.clone()),
                    CellValue::Text(d.employee_code.clone()),
                    CellValue::Text(d.full_name.clone()),
                    CellValue::Text(d.department_name.clone().unwrap_or_default()),
                    CellValue::Text(d.shift_name.clone().unwrap_or_default()),
                    CellValue::Text(d.check_in.clone().unwrap_or_default()),
                    CellValue::Text(d.check_out.clone().unwrap_or_default()),
                    CellValue::Text(d.symbol.clone()),
                    CellValue::Decimal(d.work_units),
                    CellValue::Int(d.late_minutes),
                    CellValue::Int(d.early_leave_minutes),
                    CellValue::Int(d.ot_normal_minutes),
                    CellValue::Int(d.ot_weekend_minutes),
                    CellValue::Int(d.ot_holiday_minutes),
                    CellValue::Text(format_status_vi(&d.status).to_string()),
                ]
            })
            .collect();
        zip.start_file("xl/worksheets/sheet3.xml", opts)?;
        zip.write_all(
            build_formatted_worksheet_xml(
                meta,
                &format!("BẢNG CHI TIẾT GIỜ VÀO / RA THEO NGÀY — THÁNG {}", report.year_month),
                &s3_cols,
                &s3_rows,
                true,
                false,
            )
            .as_bytes(),
        )?;

        // Sheet 4: ViPham_BatThuong
        let s4_cols = vec![
            ColumnDef { header: "STT".into(), min_width: 6.0, align: ColAlign::Center, sum_in_total: false },
            ColumnDef { header: "Ngày".into(), min_width: 12.0, align: ColAlign::Center, sum_in_total: false },
            ColumnDef { header: "Mã NV".into(), min_width: 11.0, align: ColAlign::Center, sum_in_total: false },
            ColumnDef { header: "Họ và tên".into(), min_width: 22.0, align: ColAlign::Left, sum_in_total: false },
            ColumnDef { header: "Phòng ban".into(), min_width: 18.0, align: ColAlign::Left, sum_in_total: false },
            ColumnDef { header: "Ca làm việc".into(), min_width: 15.0, align: ColAlign::Left, sum_in_total: false },
            ColumnDef { header: "Giờ vào".into(), min_width: 11.0, align: ColAlign::Center, sum_in_total: false },
            ColumnDef { header: "Giờ ra".into(), min_width: 11.0, align: ColAlign::Center, sum_in_total: false },
            ColumnDef { header: "Đi muộn (p)".into(), min_width: 12.0, align: ColAlign::Int, sum_in_total: true },
            ColumnDef { header: "Về sớm (p)".into(), min_width: 12.0, align: ColAlign::Int, sum_in_total: true },
            ColumnDef { header: "Ký hiệu".into(), min_width: 9.0, align: ColAlign::Center, sum_in_total: false },
            ColumnDef { header: "Trạng thái vi phạm".into(), min_width: 18.0, align: ColAlign::Center, sum_in_total: false },
        ];
        let s4_rows: Vec<Vec<CellValue>> = daily_rows
            .iter()
            .filter(|d| {
                d.late_minutes > 0
                    || d.early_leave_minutes > 0
                    || d.status == "missing_out"
                    || d.status == "absent"
            })
            .enumerate()
            .map(|(idx, d)| {
                vec![
                    CellValue::Int((idx + 1) as i64),
                    CellValue::Text(d.work_date.clone()),
                    CellValue::Text(d.employee_code.clone()),
                    CellValue::Text(d.full_name.clone()),
                    CellValue::Text(d.department_name.clone().unwrap_or_default()),
                    CellValue::Text(d.shift_name.clone().unwrap_or_default()),
                    CellValue::Text(d.check_in.clone().unwrap_or_default()),
                    CellValue::Text(d.check_out.clone().unwrap_or_default()),
                    CellValue::Int(d.late_minutes),
                    CellValue::Int(d.early_leave_minutes),
                    CellValue::Text(d.symbol.clone()),
                    CellValue::Text(format_status_vi(&d.status).to_string()),
                ]
            })
            .collect();
        zip.start_file("xl/worksheets/sheet4.xml", opts)?;
        zip.write_all(
            build_formatted_worksheet_xml(
                meta,
                &format!("BÁO CÁO VI PHẠM & BẤT THƯỜNG CHẤM CÔNG — THÁNG {}", report.year_month),
                &s4_cols,
                &s4_rows,
                true,
                false,
            )
            .as_bytes(),
        )?;

        zip.finish()?;
    }
    Ok(buf.into_inner())
}

pub fn report_crate_ready() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared_types::{EmployeeAttendanceReportRowDto, MonthlyMatrixEmployeeRowDto};

    #[test]
    fn test_export_monthly_matrix_4sheet_xlsx_formatted() {
        let matrix = MonthlyMatrixReportDto {
            year_month: "2026-12".to_string(),
            days_in_month: 31,
            rows: vec![MonthlyMatrixEmployeeRowDto {
                employee_id: "e1".into(),
                employee_code: "NV001".into(),
                enroll_id: 1,
                full_name: "Nguyễn Văn A".into(),
                mcc_name: Some("Nguyen Van A".into()),
                department_name: Some("Kỹ thuật".into()),
                days: vec!["X".into(); 31],
                total_work_units: 22.0,
                total_ot_hours: 4.5,
                total_late_minutes: 15,
            }],
        };
        let summary = AttendanceReportSummaryDto {
            date_from: "2026-12-01".into(),
            date_to: "2026-12-31".into(),
            total_employees: 1,
            total_worked_days: 22,
            total_punches: 44,
            total_late_days: 1,
            total_estimated_hours: 180.5,
            rows: vec![EmployeeAttendanceReportRowDto {
                employee_id: "e1".into(),
                employee_code: "NV001".into(),
                enroll_id: 1,
                full_name: "Nguyễn Văn A".into(),
                mcc_name: Some("Nguyen Van A".into()),
                department_name: Some("Kỹ thuật".into()),
                worked_days: 22,
                total_punches: 44,
                late_days: 1,
                early_leave_days: 0,
                estimated_hours: 180.5,
                first_punch_date: Some("2026-12-01".into()),
                last_punch_date: Some("2026-12-31".into()),
                work_units: 22.0,
                ot_normal_hours: 4.5,
                ot_weekend_hours: 0.0,
                ot_holiday_hours: 0.0,
                ot_weighted_hours: 6.75,
                absent_days: 0,
                leave_days: 0,
                missing_out_days: 0,
            }],
        };
        let daily = vec![DailyTimesheetDto {
            id: "d1".into(),
            employee_id: "e1".into(),
            employee_code: "NV001".into(),
            enroll_id: 1,
            full_name: "Nguyễn Văn A".into(),
            mcc_name: Some("Nguyen Van A".into()),
            department_name: Some("Kỹ thuật".into()),
            work_date: "2026-12-09".into(),
            shift_id: None,
            shift_name: Some("Ca hành chính".into()),
            check_in: Some("08:20:00".into()),
            check_out: Some("17:30:00".into()),
            work_units: 1.0,
            worked_minutes: 490,
            late_minutes: 20,
            early_leave_minutes: 0,
            ot_normal_minutes: 30,
            ot_weekend_minutes: 0,
            ot_holiday_minutes: 0,
            symbol: "M".into(),
            status: "late".into(),
            is_manually_adjusted: false,
            is_locked: false,
        }];
        let meta = ReportExportMeta {
            company_name: "CÔNG TY TNHH ABC".into(),
            company_address: "Hà Nội".into(),
            period_label: "Kỳ công: 01/12/2026 - 31/12/2026".into(),
        };

        let bytes = export_monthly_matrix_xlsx_with_meta(&matrix, &summary, &daily, &meta).unwrap();
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        assert!(archive.by_name("xl/worksheets/sheet1.xml").is_ok());
        assert!(archive.by_name("xl/worksheets/sheet2.xml").is_ok());
        assert!(archive.by_name("xl/worksheets/sheet3.xml").is_ok());
        assert!(archive.by_name("xl/worksheets/sheet4.xml").is_ok());

        let mut wb = String::new();
        std::io::Read::read_to_string(&mut archive.by_name("xl/workbook.xml").unwrap(), &mut wb).unwrap();
        assert!(wb.contains("MaTran_Thang"));
        assert!(wb.contains("TongHop_Cong_OT"));
        assert!(wb.contains("ChiTiet_VaoRa"));
        assert!(wb.contains("ViPham_BatThuong"));

        let mut s2 = String::new();
        std::io::Read::read_to_string(&mut archive.by_name("xl/worksheets/sheet2.xml").unwrap(), &mut s2).unwrap();
        assert!(s2.contains("CÔNG TY TNHH ABC"));
        assert!(s2.contains("<mergeCells"));
        assert!(s2.contains("TỔNG CỘNG"));
        assert!(s2.contains("Người lập biểu"));
    }
}
