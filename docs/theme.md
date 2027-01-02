# Theme and mockup

The values of `crates/client/theme.css` come from the approved mockup of the product. The table
pairs each theme value with its counterpart there: a custom property, or the declaration that sets
it. Change a value in both files: a test fails when the theme differs from the table
(`cargo test --package dusk listed_for_the_mockup`).

## Choosing a theme

In **Settings**, **Appearance** a person chooses **Light**, **Dark** or **System**, which follows
the device. Light counts until chosen. The choice is kept on the device, in the `localStorage` key
`dusk.theme`, and shows at once.

## Pairs

| Theme value | Mockup | Light | Dark |
|---|---|---|---|
| `--color-surface` | `--bg` | `#f6f2f8` | `#0b0810` |
| `--color-nav-surface` | `--bg`, behind `.side` | `#f6f2f8` | `#0b0810` |
| `--color-card` | `--card` | `#ffffff` | `#15101d` |
| `--color-text` | `--fg` | `#1a0a2e` | `#ffffff` |
| `--color-muted` | `--mfg` | `#5d5470` | `#aaa2b8` |
| `--color-control-border` | `--tbd-a1a1aa`, the `.ck2` border | `#a1a1aa` | `#4a3f5a` |
| `--color-border` | `--bd` | `#e4dcec` | `#332a40` |
| `--color-nav-text` | `--tfg-3b2f52` | `#3b2f52` | `#ece6f5` |
| `--color-nav-text-strong` | `--accent` | `#190f2e` | `#f1ebf7` |
| `--color-nav-highlight` | `--violet-tint` | `#efe9f5` | `#201829` |
| `--color-nav-hover` | `--tbg-ece5f2` | `#ece5f2` | `#201829` |
| `--color-ring` | `--ring` | `#5d5470` | `#f1ebf7` |
| `--color-success` | `--ok` | `#1f7a3a` | `#4ade80` |
| `--color-warning` | `--wa` | `#b45309` | `#fbbf24` |
| `--color-attention` | `--wa` | `#b45309` | `#fbbf24` |
| `--color-info` | `--in` | `#1d4ed8` | `#93c5fd` |
| `--color-action` | `--pri` | `#190f2e` | `#c51b61` |
| `--color-action-text` | `--onpri` | `#ffffff` | `#ffffff` |
| `--color-action-hover` | `.btn.p:hover` background | `#33274f` | `#e0246f` |
| `--color-badge-neutral` | `--muted` | `#f1ecf5` | `#201829` |
| `--color-badge-neutral-text` | `--fg` | `#1a0a2e` | `#ffffff` |
| `--color-badge-good` | `--okb` | `#dcfce7` | `#11351f` |
| `--color-badge-good-text` | `--ok` | `#1f7a3a` | `#4ade80` |
| `--color-badge-warning` | `--wab` | `#fef9c3` | `#3d2c0a` |
| `--color-badge-warning-text` | `--wa` | `#b45309` | `#fbbf24` |
| `--color-badge-bad` | `--bab` | `#fee2e2` | `#45131c` |
| `--color-badge-bad-text` | `--ba` | `#c62828` | `#f87171` |
| `--color-badge-info` | `--inb` | `#dbeafe` | `#132a52` |
| `--color-badge-info-text` | `--in` | `#1d4ed8` | `#93c5fd` |
| `--color-banner-success` | `--tbg-f0fdf4` | `#f0fdf4` | `#163b22` |
| `--color-banner-success-border` | `--tbd-bbf7d0` | `#bbf7d0` | `#2a6f42` |
| `--color-banner-warning` | `--tbg-fefce8` | `#fefce8` | `#3b3816` |
| `--color-banner-warning-border` | `--tbd-fde68a` | `#fde68a` | `#6f612a` |
| `--color-banner-info` | `--tbg-eff6ff` | `#eff6ff` | `#16273b` |
| `--color-banner-info-border` | `--tbd-bfdbfe` | `#bfdbfe` | `#2a496f` |
| `--color-notice` | `#auth .warn` background | `#fffaeb` | `#2a2412` |
| `--color-notice-border` | `#auth .warn` border | `#f1dca0` | `#5a4a1c` |
| `--color-toast` | `--pri`, behind `.toast` | `#190f2e` | `#c51b61` |
| `--color-toast-text` | `--onpri`, in `.toast` | `#ffffff` | `#ffffff` |
| `--color-shadow` | shadow of `.toast` and `.modal` | `rgb(0 0 0 / 0.2)` | `rgb(0 0 0 / 0.2)` |
| `--color-scrim` | `.scrim` background | `rgb(9 9 11 / 0.28)` | `rgb(9 9 11 / 0.28)` |
| `--color-panel-shadow` | shadow of `.drawer` | `rgb(0 0 0 / 0.12)` | `rgb(0 0 0 / 0.12)` |
| `--color-side-scrim` | `.app.navopen .navscrim` background, at 760px and less | `rgb(0 0 0 / 0.4)` | `rgb(0 0 0 / 0.4)` |
| `--color-side-shadow` | shadow colour of `.app.navopen .side` | `rgb(0 0 0 / 0.3)` | `rgb(0 0 0 / 0.3)` |
| `--font-family` | `body` font-family | `Inter, system-ui, -apple-system, sans-serif` | `Inter, system-ui, -apple-system, sans-serif` |
| `--font-family-mono` | `code` font-family | `"Geist Mono", ui-monospace, monospace` | `"Geist Mono", ui-monospace, monospace` |
| `--font-family-brand` | `.wm` font-family | `Rationale, Inter, system-ui, sans-serif` | `Rationale, Inter, system-ui, sans-serif` |
| `--line-height` | `body` line-height | `1.5` | `1.5` |
| `--line-height-heading` | `.ph h1` line-height | `1.2` | `1.2` |
| `--letter-spacing-heading` | `.ph h1` letter-spacing | `-0.015em` | `-0.015em` |
| `--letter-spacing-brand` | `.wm` letter-spacing | `0.08em` | `0.08em` |
| `--font-size-xs` | `.badge` font-size | `12px` | `12px` |
| `--font-size-sm` | `.ni` font-size, the entry text | `13px` | `13px` |
| `--font-size-md` | `body` font-size | `14px` | `14px` |
| `--font-size-lg` | `.ch h3` font-size | `16px` | `16px` |
| `--font-size-xl` | `.wm` font-size | `20px` | `20px` |
| `--font-size-xxl` | `.ph h1` font-size, the heading text | `24px` | `24px` |
| `--width-side` | `.app` first column, the sidebar width | `220px` | `220px` |
| `--width-side-menu` | `.side` width, at 760px and less | `264px` | `264px` |
| `--size-menu-button` | `.hamb` width and height | `40px` | `40px` |
| `--size-menu-icon` | `.hamb` svg width and height | `20px` | `20px` |
| `--height-menu-link` | `.side .ni` min-height, at 760px and less | `44px` | `44px` |
| `--space-page-narrow` | `.content` left and right padding, at 760px and less | `14px` | `14px` |
| `--shadow-side` | box-shadow of `.app.navopen .side` | `0 0 30px var(--color-side-shadow)` | `0 0 30px var(--color-side-shadow)` |
| `--height-bar` | `.bar` height, the top bar height | `52px` | `52px` |
| `--height-side-foot` | `.sfoot.swfoot` height, with the signed-in person in it | `75.7px` | `75.7px` |
| `--radius-md` | `.ni` border-radius, the entry radius | `6px` | `6px` |
| `--space-entry` | `.ni` padding, above and below | `6px` | `6px` |
| `--space-sm` | `.ni` padding, at the sides | `8px` | `8px` |
| `--space-page-top` | `.content` padding, above | `22px` | `22px` |
| `--space-xl` | `.content` padding, at the sides | `24px` | `24px` |
| `--space-page-bottom` | `.content` padding, below | `40px` | `40px` |
| `--space-hair` | `.badge` padding, above and below | `1px` | `1px` |
| `--space-md` | `.cb` padding, above | `12px` | `12px` |
| `--space-lg` | `.cb` padding, at the sides | `16px` | `16px` |
| `--space-heading` | `th` padding, above and below | `9px` | `9px` |
| `--space-cell` | `td` padding, above and below | `10px` | `10px` |
| `--space-card-top` | `.ch` padding, above | `14px` | `14px` |
| `--space-field` | `.field` gap | `6px` | `6px` |
| `--space-input` | `input.in` padding, above and below | `7px` | `7px` |
| `--space-toast` | `.toast` bottom | `20px` | `20px` |
| `--space-dialog` | `.dh` padding, at the sides | `18px` | `18px` |
| `--space-title` | `.dh p` margin-top | `2px` | `2px` |
| `--radius-lg` | `.card` border-radius | `14px` | `14px` |
| `--radius-full` | `.badge` border-radius | `999px` | `999px` |
| `--radius-cell-badge` | `td .badge` border-radius | `12px` | `12px` |
| `--radius-input` | `--r` | `8px` | `8px` |
| `--radius-banner` | `.alert` border-radius | `10px` | `10px` |
| `--width-focus` | `:focus-visible` outline width | `2px` | `2px` |
| `--width-border` | border width of `.side` and `.bar` | `1px` | `1px` |
| `--width-dialog` | `.modal` width | `620px` | `620px` |
| `--color-logo-tile` | `.logo` background, behind the picture | `#1a1033` | `#1a1033` |
| `--size-icon` | `svg.lucide` width and height | `16px` | `16px` |
| `--size-logo` | `.logo` width and height | `28px` | `28px` |
| `--size-logo-image` | `.logo` background size | `64%` | `64%` |
| `--radius-logo` | `.logo` border-radius | `24%` | `24%` |
| `--shadow-current` | `.ni.on` box-shadow | `inset 3px 0 0 var(--color-nav-text-strong)` | `inset 3px 0 0 var(--color-nav-text-strong)` |
| `--shadow-toast` | `.toast` box-shadow | `0 6px 20px var(--color-shadow)` | `0 6px 20px var(--color-shadow)` |
| `--shadow-dialog` | `.modal` box-shadow | `0 20px 50px var(--color-shadow)` | `0 20px 50px var(--color-shadow)` |
| `--size-checkbox` | `.ck2` width and height | `17px` | `17px` |
| `--radius-checkbox` | `.ck2` border-radius | `5px` | `5px` |
| `--color-switch-off` | `--tbg-d4d4d8`, `.sw` that is off | `#d4d4d8` | `#332a40` |
| `--color-switch-knob` | `.sw:after` background | `#ffffff` | `#ffffff` |
| `--width-switch` | `.sw` width | `40px` | `40px` |
| `--height-switch` | `.sw` height | `24px` | `24px` |
| `--size-switch-knob` | `.sw:after` width and height | `18px` | `18px` |
| `--space-switch` | `.sw:after` top and left | `3px` | `3px` |
| `--shadow-switch` | `.sw:after` box-shadow | `0 1px 2px var(--color-shadow)` | `0 1px 2px var(--color-shadow)` |
| `--size-tick` | `.ck2 svg.lucide` width and height | `12px` | `12px` |
| `--height-text-area` | `textarea.in` min-height | `72px` | `72px` |
| `--width-panel` | `.drawer` width | `500px` | `500px` |
| `--width-record` | `.cb` of the page of a record, `max-width` | `760px` | `760px` |
| `--width-link-kind` | `.dsec .chip.lk::before` min-width | `78px` | `78px` |
| `--letter-spacing-title` | `h2` letter-spacing, in `.dh` | `-0.03em` | `-0.03em` |
| `--shadow-panel` | `.drawer` box-shadow | `-8px 0 30px var(--color-panel-shadow)` | `-8px 0 30px var(--color-panel-shadow)` |
| `--height-button` | `.btn` height | `34px` | `34px` |
| `--space-button` | `.btn` padding, at the sides | `12px` | `12px` |
| `--height-button-small` | `.btn.sm` height | `28px` | `28px` |
| `--space-button-small` | `.btn.sm` padding, at the sides | `9px` | `9px` |
| `--color-avatar` | `--tbg-e4e4e7`, behind `.av` | `#e4e4e7` | `#332a40` |
| `--color-avatar-text` | `--tfg-3f3f46`, in `.av` | `#3f3f46` | `#ece6f5` |
| `--height-progress` | `.prog` height | `8px` | `8px` |
| `--size-avatar` | `.av` width and height | `26px` | `26px` |
| `--color-menu-shadow` | shadow of `.swmenu` | `rgb(0 0 0 / 0.18)` | `rgb(0 0 0 / 0.18)` |
| `--shadow-menu` | `.swmenu` box-shadow | `0 8px 24px var(--color-menu-shadow)` | `0 8px 24px var(--color-menu-shadow)` |
| `--radius-menu` | `.swmenu` border-radius | `12px` | `12px` |
| `--space-menu-gap` | `.swmenu` gap | `2px` | `2px` |
| `--line-height-tight` | `.swwho` line-height | `1.3` | `1.3` |
| `--space-mark` | `.thsort` gap | `5px` | `5px` |
| `--color-link` | `--link` | `#c51b61` | `#ff8fb8` |
| `--size-help` | `.helpfab` width and height | `32px` | `32px` |
| `--size-help-icon` | picture in `.helpfab`, width and height | `22px` | `22px` |
| `--opacity-help` | `.helpfab` opacity | `0.75` | `0.75` |
| `--width-help` | `.helpside` width | `360px` | `360px` |
| `--color-help-shadow` | shadow of `.helpside` | `rgb(0 0 0 / 0.08)` | `rgb(0 0 0 / 0.08)` |
| `--shadow-help` | `.helpside` box-shadow | `-8px 0 30px var(--color-help-shadow)` | `-8px 0 30px var(--color-help-shadow)` |
| `--font-family-auth` | `#auth` font-family | `Inter, system-ui, sans-serif` | `Inter, system-ui, sans-serif` |
| `--width-sections` | `.setlay` first column | `210px` | `210px` |
| `--space-sections` | `.setlay` gap | `28px` | `28px` |
| `--space-section-group` | `.setnav` gap | `14px` | `14px` |
| `--letter-spacing-group` | `.setnav h4` letter-spacing | `0.06em` | `0.06em` |
| `--size-section-icon` | `.setnav svg` width and height | `15px` | `15px` |
| `--width-auth` | `#auth .ac` max-width | `440px` | `440px` |
| `--size-auth-logo` | `#auth .alogo` width and height | `44px` | `44px` |
| `--radius-auth` | `#auth .acard` border-radius | `12px` | `12px` |
| `--line-height-auth` | `#auth h1` line-height | `1.25` | `1.25` |

## Without a counterpart

The mockup has no error message in a box and no searchable select, and nothing sets these widths:

- `--color-banner-error`
- `--color-banner-error-border`
- `--width-message-text`
- `--height-list`
- `--shadow-list`
- `--height-help-area`, the height of the areas in the gallery that hold a page help
