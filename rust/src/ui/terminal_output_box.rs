use ink_tui::prelude::*;

#[component]
pub fn TerminalOutputBox(message: String, command: String, output_lines: Vec<String>, max_lines: usize) -> Element {
    let WindowSize { columns, rows } = use_window_size();
    jsx! {
        // As high as the list, so that nothing moves once loading is done.
        <Box flexDirection="column" padding={1} minHeight={rows.max(1)}>
            <Text color="greenBright" bold>" ripen " <Text color="gray">"- interactive dependency updater"</Text></Text>
            <Box marginTop={1}>
                <Text color="gray">{message}</Text>
            </Box>
            <Box
                flexDirection="column"
                marginTop={1}
                borderStyle="round"
                borderColor="gray"
                paddingX={1}
                width={columns.saturating_sub(4).min(64)}
                height={max_lines + 3}
                overflow="hidden"
            >
                if !command.is_empty() {
                    <Box>
                        <Text color="gray">"$ "</Text>
                        <Text color="gray">{command}</Text>
                    </Box>
                }
                for (index, line) in output_lines.into_iter().enumerate() {
                    let is_problem = line.contains("WARN") || line.contains("ERR");
                    <Text key={index} color={if is_problem { "yellow" } else { "gray" }} wrap="truncate">{line}</Text>
                }
            </Box>
        </Box>
    }
}
