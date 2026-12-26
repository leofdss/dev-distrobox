use crate::project::Project;
use std::{fs, io, path::Path};

pub(super) fn read(project: &Project) -> io::Result<Vec<String>> {
    let path = project.directory().join(".vscode/extensions.json");
    let contents = match fs::read_to_string(&path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(io::Error::new(
                error.kind(),
                format!("{}: {error}", display(&path)),
            ));
        }
    };
    parse(&contents).map_err(|message| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{}: {message}", display(&path)),
        )
    })
}

fn display(path: &Path) -> String {
    path.display().to_string()
}

fn parse(contents: &str) -> Result<Vec<String>, String> {
    let mut parser = Parser {
        bytes: contents.as_bytes(),
        index: 0,
    };
    parser.parse_file()
}

struct Parser<'a> {
    bytes: &'a [u8],
    index: usize,
}

impl Parser<'_> {
    fn parse_file(&mut self) -> Result<Vec<String>, String> {
        self.skip_space()?;
        self.expect(b'{')?;
        self.skip_space()?;
        let mut recommendations = Vec::new();
        if self.take(b'}') {
            self.finish()?;
            return Ok(recommendations);
        }
        loop {
            self.skip_space()?;
            let key = self.parse_string()?;
            self.skip_space()?;
            self.expect(b':')?;
            if key == "recommendations" {
                recommendations = self.parse_string_array()?;
            } else {
                self.skip_value()?;
            }
            self.skip_space()?;
            if self.take(b'}') {
                break;
            }
            self.expect(b',')?;
            self.skip_space()?;
            if self.take(b'}') {
                break;
            }
        }
        self.finish()?;
        Ok(recommendations)
    }

    fn finish(&mut self) -> Result<(), String> {
        self.skip_space()?;
        if self.index == self.bytes.len() {
            Ok(())
        } else {
            Err("unexpected content after the JSON object".to_owned())
        }
    }

    fn parse_string_array(&mut self) -> Result<Vec<String>, String> {
        self.skip_space()?;
        self.expect(b'[')?;
        let mut values = Vec::new();
        self.skip_space()?;
        if self.take(b']') {
            return Ok(values);
        }
        loop {
            values.push(self.parse_string()?);
            self.skip_space()?;
            if self.take(b']') {
                break;
            }
            self.expect(b',')?;
            self.skip_space()?;
            if self.take(b']') {
                break;
            }
        }
        Ok(values)
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.skip_space()?;
        self.expect(b'"')?;
        let mut output = Vec::new();
        loop {
            let Some(byte) = self.peek() else {
                return Err("unterminated JSON string".to_owned());
            };
            self.index += 1;
            match byte {
                b'"' => {
                    return String::from_utf8(output)
                        .map_err(|_| "JSON string is not valid UTF-8".to_owned());
                }
                b'\\' => {
                    let Some(escape) = self.peek() else {
                        return Err("unterminated JSON escape".to_owned());
                    };
                    self.index += 1;
                    match escape {
                        b'"' => output.push(b'"'),
                        b'\\' => output.push(b'\\'),
                        b'/' => output.push(b'/'),
                        b'b' => output.push(0x08),
                        b'f' => output.push(0x0c),
                        b'n' => output.push(b'\n'),
                        b'r' => output.push(b'\r'),
                        b't' => output.push(b'\t'),
                        b'u' => {
                            let character = self.parse_unicode_escape()?;
                            let mut buffer = [0; 4];
                            output.extend_from_slice(character.encode_utf8(&mut buffer).as_bytes());
                        }
                        _ => {
                            return Err(format!("invalid JSON escape \\{}", char::from(escape)));
                        }
                    }
                }
                0x00..=0x1f => {
                    return Err("unescaped control character in JSON string".to_owned());
                }
                _ => output.push(byte),
            }
        }
    }

    fn parse_unicode_escape(&mut self) -> Result<char, String> {
        let first = self.parse_hex_digits()?;
        let code = if (0xd800..=0xdbff).contains(&first) {
            if !self.take(b'\\') || !self.take(b'u') {
                return Err("unpaired UTF-16 surrogate in JSON string".to_owned());
            }
            let second = self.parse_hex_digits()?;
            if !(0xdc00..=0xdfff).contains(&second) {
                return Err("invalid UTF-16 surrogate pair in JSON string".to_owned());
            }
            0x1_0000 + ((u32::from(first) - 0xd800) << 10) + (u32::from(second) - 0xdc00)
        } else if (0xdc00..=0xdfff).contains(&first) {
            return Err("unpaired UTF-16 surrogate in JSON string".to_owned());
        } else {
            u32::from(first)
        };
        char::from_u32(code).ok_or_else(|| "invalid Unicode escape in JSON string".to_owned())
    }

    fn parse_hex_digits(&mut self) -> Result<u16, String> {
        let end = self
            .index
            .checked_add(4)
            .ok_or_else(|| "invalid Unicode escape in JSON string".to_owned())?;
        let digits = self
            .bytes
            .get(self.index..end)
            .ok_or_else(|| "short Unicode escape in JSON string".to_owned())?;
        let mut value = 0u16;
        for &digit in digits {
            let nibble = char::from(digit)
                .to_digit(16)
                .ok_or_else(|| "invalid Unicode escape in JSON string".to_owned())?;
            value = (value << 4) | nibble as u16;
        }
        self.index = end;
        Ok(value)
    }

    fn skip_value(&mut self) -> Result<(), String> {
        self.skip_space()?;
        match self.peek() {
            Some(b'"') => {
                self.parse_string()?;
            }
            Some(b'{') => {
                self.index += 1;
                self.skip_space()?;
                if !self.take(b'}') {
                    loop {
                        self.parse_string()?;
                        self.skip_space()?;
                        self.expect(b':')?;
                        self.skip_value()?;
                        self.skip_space()?;
                        if self.take(b'}') {
                            break;
                        }
                        self.expect(b',')?;
                        self.skip_space()?;
                        if self.take(b'}') {
                            break;
                        }
                    }
                }
            }
            Some(b'[') => {
                self.index += 1;
                self.skip_space()?;
                if !self.take(b']') {
                    loop {
                        self.skip_value()?;
                        self.skip_space()?;
                        if self.take(b']') {
                            break;
                        }
                        self.expect(b',')?;
                        self.skip_space()?;
                        if self.take(b']') {
                            break;
                        }
                    }
                }
            }
            Some(b't') => self.expect_literal(b"true")?,
            Some(b'f') => self.expect_literal(b"false")?,
            Some(b'n') => self.expect_literal(b"null")?,
            Some(b'-') | Some(b'0'..=b'9') => self.skip_number()?,
            _ => return Err("expected a JSON value".to_owned()),
        }
        Ok(())
    }

    fn skip_number(&mut self) -> Result<(), String> {
        self.take(b'-');
        let digits = self.index;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.index += 1;
        }
        if self.index == digits {
            return Err("invalid JSON number".to_owned());
        }
        if self.take(b'.') {
            let fraction = self.index;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.index += 1;
            }
            if self.index == fraction {
                return Err("invalid JSON number".to_owned());
            }
        }
        if matches!(self.peek(), Some(b'e') | Some(b'E')) {
            self.index += 1;
            if matches!(self.peek(), Some(b'+') | Some(b'-')) {
                self.index += 1;
            }
            let exponent = self.index;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.index += 1;
            }
            if self.index == exponent {
                return Err("invalid JSON number".to_owned());
            }
        }
        Ok(())
    }

    fn expect_literal(&mut self, literal: &[u8]) -> Result<(), String> {
        if self.remaining().starts_with(literal) {
            self.index += literal.len();
            Ok(())
        } else {
            Err("invalid JSON literal".to_owned())
        }
    }

    fn skip_space(&mut self) -> Result<(), String> {
        loop {
            while matches!(self.peek(), Some(byte) if byte.is_ascii_whitespace()) {
                self.index += 1;
            }
            if self.remaining().starts_with(b"//") {
                while let Some(byte) = self.peek() {
                    self.index += 1;
                    if byte == b'\n' {
                        break;
                    }
                }
            } else if self.remaining().starts_with(b"/*") {
                self.index += 2;
                let end = self
                    .remaining()
                    .windows(2)
                    .position(|pair| pair == b"*/")
                    .ok_or_else(|| "unterminated comment in JSON file".to_owned())?;
                self.index += end + 2;
            } else {
                return Ok(());
            }
        }
    }

    fn remaining(&self) -> &[u8] {
        &self.bytes[self.index..]
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.index).copied()
    }

    fn take(&mut self, byte: u8) -> bool {
        if self.peek() == Some(byte) {
            self.index += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, byte: u8) -> Result<(), String> {
        if self.take(byte) {
            Ok(())
        } else {
            Err(format!("expected '{}' in JSON file", char::from(byte)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn reads_recommendations_with_comments_trailing_commas_and_escapes() {
        let contents = r#"{
            // Workspace recommendations
            "recommendations": [
                "rust-lang.rust-analyzer",
                "fill-labs.\u0064ependi",
            ],
            "unwantedRecommendations": ["ignored.extension"],
        }"#;
        assert_eq!(
            parse(contents).unwrap(),
            vec![
                "rust-lang.rust-analyzer".to_owned(),
                "fill-labs.dependi".to_owned()
            ]
        );
    }

    #[test]
    fn returns_no_recommendations_when_the_key_is_missing() {
        assert_eq!(
            parse(r#"{"unwantedRecommendations":["x.y"]}"#).unwrap(),
            Vec::<String>::new()
        );
        assert_eq!(parse("{}").unwrap(), Vec::<String>::new());
    }

    #[test]
    fn rejects_recommendations_that_are_not_strings() {
        assert!(parse(r#"{"recommendations":["x.y", 1]}"#).is_err());
        assert!(parse(r#"{"recommendations":"x.y"}"#).is_err());
    }

    #[test]
    fn rejects_malformed_json() {
        assert!(parse(r#"{"recommendations": ["x.y"]"#).is_err());
        assert!(parse(r#"{"recommendations": ["x.y"]} trailing"#).is_err());
        assert!(parse(r#"{"recommendations": ["\u00"]}"#).is_err());
    }
}
