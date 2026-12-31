#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeySpec {
    pub raw: String,
    pub valid: bool,
    pub need_win: bool,
    pub need_ctrl: bool,
    pub need_alt: bool,
    pub need_shift: bool,
    pub vk_code: u32,
    pub error: String,
}

impl HotkeySpec {
    pub fn parse(text: &str) -> Self {
        let mut spec = Self {
            raw: text.to_string(),
            valid: false,
            need_win: false,
            need_ctrl: false,
            need_alt: false,
            need_shift: false,
            vk_code: 0,
            error: String::new(),
        };

        if text.trim().is_empty() {
            spec.error = "Empty hotkey".into();
            return spec;
        }

        let mut vk: u32 = 0;
        for raw_part in text.split('+') {
            let p = raw_part.trim();
            if p.is_empty() {
                continue;
            }
            let u = p.to_ascii_uppercase();
            match u.as_str() {
                "WIN" | "LWIN" | "RWIN" | "WINDOWS" => spec.need_win = true,
                "CTRL" | "CONTROL" => spec.need_ctrl = true,
                "ALT" | "MENU" => spec.need_alt = true,
                "SHIFT" => spec.need_shift = true,
                _ => {
                    if vk != 0 {
                        spec.error = "Multiple keys".into();
                        return spec;
                    }
                    vk = Self::parse_key_vk(&u);
                    if vk == 0 {
                        spec.error = format!("Unknown key '{p}'");
                        return spec;
                    }
                }
            }
        }

        if vk == 0 || (!spec.need_win && !spec.need_ctrl && !spec.need_alt && !spec.need_shift) {
            spec.error = "Hotkey requires a modifier and a key".into();
            return spec;
        }

        spec.vk_code = vk;
        spec.valid = true;
        spec
    }

    fn parse_key_vk(u: &str) -> u32 {
        let bytes = u.as_bytes();
        if bytes.len() == 1
            && (bytes[0].is_ascii_uppercase() || bytes[0].is_ascii_digit())
        {
            return bytes[0] as u32;
        }
        if u.len() >= 2 && u.starts_with('F') {
            if let Ok(n) = u[1..].parse::<u32>() {
                if (1..=24).contains(&n) {
                    return 0x6F + n;
                }
            }
        }
        match u {
            "SPACE" => 0x20,
            "TAB" => 0x09,
            "ENTER" | "RETURN" => 0x0D,
            _ => 0,
        }
    }

    pub fn same_binding_as(&self, other: &Self) -> bool {
        self.valid
            && other.valid
            && self.vk_code == other.vk_code
            && self.need_win == other.need_win
            && self.need_ctrl == other.need_ctrl
            && self.need_alt == other.need_alt
            && self.need_shift == other.need_shift
    }

    pub fn modifiers_match(&self, win: bool, ctrl: bool, alt: bool, shift: bool) -> bool {
        win == self.need_win
            && ctrl == self.need_ctrl
            && alt == self.need_alt
            && shift == self.need_shift
    }
}
