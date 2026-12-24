use ink_tui::prelude::*;

#[component]
pub fn SettingsToggle(label: String, description: String, checked: bool, focused: bool, disabled: bool) -> Element {
    let label_color = match (disabled, focused) {
        (true, _) => "gray",
        (false, true) => "whiteBright",
        (false, false) => "white",
    };
    jsx! {
        <Box flexDirection="column">
            <Box gap={1}>
                <Text dimColor={disabled} color="greenBright">{if focused { ">" } else { " " }}</Text>
                <Text dimColor={disabled} color={if checked && !disabled { "greenBright" } else { "gray" }}>
                    "[" {if checked { "x" } else { " " }} "]"
                </Text>
                <Text dimColor={disabled} bold={focused} color={label_color}>{label}</Text>
            </Box>
            <Box marginLeft={6}>
                <Text dimColor={disabled} color="gray">{description}</Text>
            </Box>
        </Box>
    }
}
