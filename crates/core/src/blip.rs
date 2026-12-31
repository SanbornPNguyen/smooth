pub const NAME: &str = "Blip";
pub const FAMILY: &str = "BlipStudioInc.BlipApp_eydxbjyejh39j";

pub fn installed(id: &str, name: &str) -> bool {
    id.split_once('!').is_some_and(|(family, _)| family.eq_ignore_ascii_case(FAMILY)) || name.eq_ignore_ascii_case(NAME)
}

pub fn send_command(label: &str) -> bool {
    let label = label.split('\t').next().unwrap_or_default().replace('&', "");
    let action = label.trim().trim_end_matches(['.', '…']).trim_end();
    ["Blip", "Send with Blip", "Send via Blip", "Send to Blip", "Share with Blip", "Share via Blip"].iter().any(|s| action.eq_ignore_ascii_case(s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_store_name_can_change() {
        assert!(installed("BlipStudioInc.BlipApp_eydxbjyejh39j!App", "Blip: Send Files in a Click"));
        assert!(installed("Blip.lnk", "Blip"));
        assert!(!installed("BlipStudioInc.BlipApp_other!App", "Blipper"));
    }

    #[test]
    fn only_explicit_send_commands_match() {
        for yes in ["Blip", "&Blip...", "Send with B&lip…", "Blip\tCtrl+B"] {
            assert!(send_command(yes), "{yes}");
        }
        for no in ["Remove from Blip", "Add to \"blip.zip\"", "Compress to my blip file.7z", "Extract to Blip", "Blipper", ""] {
            assert!(!send_command(no), "{no}");
        }
    }
}
