# Theoria desktop

Keep the existing compact desktop layout on macOS, Windows and Linux. The window opens at
1120 × 720 points with an 840 × 600 minimum. Its 44-point title strip leaves the window
controls accessible when the sidebar is collapsed. Use the semantic colors in
`src/theme.json`, 14-point body text, 28/34 headings, 8-point controls and 24-point
content insets. Keep system dialogs and NSH Lucide icons.

## Motion inventory

| Interaction | Feedback | Reduced motion |
| --- | --- | --- |
| Buttons and navigation | Short hover wash and pressed opacity using the shared 150 ms transition | Immediate color and opacity |
| Settings menus and file pickers | Native open, checkmark and dismissal | System preference |
| Sidebar, routes and table filters | Replace the selected content immediately, retain the shell | Same |
| Composer and result comparison | Follow pointer position during drag and resize | Same, no inertia |
| Agent state, progress, selections and errors | Update values in place without moving surrounding controls | Same |
