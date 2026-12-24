use ink_tui::prelude::*;

#[component]
fn Choice(label: String, is_selected: bool) -> Element {
    jsx! {
        <Text>
            if is_selected { <Text color="greenBright">"❯ "</Text> } else { <Text>"  "</Text> }
            <Text color={if is_selected { "white" } else { "gray" }}>{label}</Text>
        </Text>
    }
}

#[component]
pub fn SelfUpdatePrompt(
    current_version: String,
    latest_version: String,
    on_update: Callback,
    on_skip: Callback,
) -> Element {
    let (selected, set_selected) = use_state(|| 0);

    use_input(move |_, key| {
        if key.up_arrow {
            set_selected.set(0);
        }
        if key.down_arrow {
            set_selected.set(1);
        }
        if key.return_ {
            if selected == 0 { on_update.call() } else { on_skip.call() }
        }
    });

    jsx! {
        <Box flexDirection="column" padding={1}>
            <Text color="greenBright" bold>" ripen"</Text>
            <Box marginTop={1}>
                <Text>
                    "A new version is available!  "
                    <Text color="gray">{current_version}</Text>
                    <Text color="gray">" → "</Text>
                    <Text color="greenBright">{latest_version}</Text>
                </Text>
            </Box>
            <Box marginTop={1} flexDirection="column">
                <Choice label="Update (copies command to clipboard)" isSelected={selected == 0} />
                <Choice label="Skip" isSelected={selected == 1} />
            </Box>
        </Box>
    }
}
