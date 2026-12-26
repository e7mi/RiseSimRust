use crate::parse_util::parse_int;
use crate::SimResult;
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;

// C# CsvOperation.ReadAllText 相当。
// ファイルまたはディレクトリが無ければ空文字列。BOM 除去、先頭 '#' 除去、
// 生産素材の重複ヘッダをリネームする。
pub fn read_csv_text(path: &Path) -> SimResult<String> {
    let mut text = match read_text(path) {
        Err(crate::SimError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(String::new())
        }
        text => text?,
    };
    if let Some(stripped) = text.strip_prefix('#') {
        text = stripped.to_string();
    }
    // 同名ヘッダーは利用不可なので小細工 (CsvOperation.cs:935-938)
    text = text.replace("生産素材1,個数", "生産素材1,生産素材個数1");
    text = text.replace("生産素材2,個数", "生産素材2,生産素材個数2");
    text = text.replace("生産素材3,個数", "生産素材3,生産素材個数3");
    text = text.replace("生産素材4,個数", "生産素材4,生産素材個数4");
    Ok(text)
}

// Reads UTF-8 text without its byte order mark. Replacing bytes that are not UTF-8 (a
// file saved by Excel, say) would garble the names, and the next save would make that
// permanent.
pub fn read_text(path: &Path) -> SimResult<String> {
    let text = String::from_utf8(std::fs::read(path)?).map_err(|_| {
        crate::SimError::InvalidData(format!(
            "{} の文字コードが UTF-8 ではありません",
            path.display()
        ))
    })?;
    Ok(match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_string(),
        None => text,
    })
}

// ヘッダ名で列を引ける CSV テーブル。重複ヘッダは先勝ち。
pub struct CsvTable {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    index: HashMap<String, usize>,
}

impl CsvTable {
    pub fn parse(text: &str) -> SimResult<CsvTable> {
        if text.trim().is_empty() {
            return Ok(CsvTable {
                headers: Vec::new(),
                rows: Vec::new(),
                index: HashMap::new(),
            });
        }
        let mut rdr = csv::ReaderBuilder::new()
            .flexible(true)
            .from_reader(text.as_bytes());
        let headers: Vec<String> = rdr
            .headers()
            .map_err(crate::SimError::Csv)?
            .iter()
            .map(|s| s.to_string())
            .collect();
        let mut index = HashMap::new();
        for (i, h) in headers.iter().enumerate() {
            index.entry(h.clone()).or_insert(i);
        }
        let mut rows = Vec::new();
        for rec in rdr.records() {
            let rec = rec.map_err(crate::SimError::Csv)?;
            rows.push(rec.iter().map(|s| s.to_string()).collect());
        }
        Ok(CsvTable {
            headers,
            rows,
            index,
        })
    }

    // A file with other columns would be read as empty values, and the next save would
    // make that permanent.
    pub fn require(self, path: &Path, names: &[&str]) -> SimResult<CsvTable> {
        let missing = names.iter().find(|name| !self.has_header(name));
        match missing.filter(|_| !self.headers.is_empty()) {
            Some(name) => Err(crate::SimError::InvalidData(format!(
                "{} の1行目に「{name}」の列がありません",
                path.display()
            ))),
            None => Ok(self),
        }
    }

    pub fn has_header(&self, name: &str) -> bool {
        self.index.contains_key(name)
    }

    // ヘッダ名でセルを引く。列が無い・行が短い場合は None。
    pub fn get<'a>(&self, row: &'a [String], name: &str) -> Option<&'a str> {
        let i = self.index.get(name)?;
        row.get(*i).map(|s| s.as_str())
    }

    // C# の line[columnName] 相当。列が無ければ空文字列 (C# は例外を投げるが
    // 呼び出し側で catch して既定値にしているので、こちらでは最初から空として扱う)。
    pub fn cell<'a>(&self, row: &'a [String], name: &str) -> &'a str {
        self.get(row, name).unwrap_or("")
    }

    // C# ParseUtil.LoadConfigItem 相当
    pub fn config_int(&self, row: &[String], name: &str, default: i32) -> i32 {
        match self.get(row, name) {
            Some(v) => parse_int(v, default),
            None => default,
        }
    }

    pub fn config_str(&self, row: &[String], name: &str, default: &str) -> String {
        match self.get(row, name) {
            Some(v) => v.to_string(),
            None => default.to_string(),
        }
    }
}

// C# CsvWriter.WriteToText 相当。CRLF 終端・必要時クォート。
pub fn write_csv_crlf(path: &Path, headers: &[&str], rows: &[Vec<String>]) -> SimResult<()> {
    let mut wtr = csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .from_writer(Vec::new());
    wtr.write_record(headers.iter())?;
    for row in rows {
        wtr.write_record(row.iter())?;
    }
    let bytes = wtr
        .into_inner()
        .map_err(|e| crate::SimError::InvalidData(format!("csv write error: {e}")))?;
    write_atomic(path, &bytes)
}

// atomic write: 親ディレクトリ作成・UUID 一時ファイル・sync_all・rename・失敗時一時ファイル削除
pub fn write_atomic(path: &Path, bytes: &[u8]) -> SimResult<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let tmp_name = format!(
        "{}.tmp.{}",
        path.file_name().unwrap_or_default().to_string_lossy(),
        uuid::Uuid::new_v4()
    );
    let tmp_path = path.with_file_name(tmp_name);
    let write_result = (|| -> SimResult<()> {
        let mut f = std::fs::File::create(&tmp_path)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp_path, path)?;
        Ok(())
    })();
    if write_result.is_err() {
        let _ = std::fs::remove_file(&tmp_path);
    }
    write_result
}
