# Theming

Theming is supported in `perspective-viewer` and its accompanying plugins. A
number of themes come bundled with `perspective-viewer`; you can import any of
these themes directly into your app, and the `perspective-viewer`s will be
themed accordingly:

```javascript
// Themes based on Thought Merchants's Prospective design. `pro.css` ("Pro")
// follows the page's `color-scheme`, or `prefers-color-scheme` when the page
// declares none; `pro-light.css` ("Pro Light") and `pro-dark.css`
// ("Pro Dark") pin one scheme.
import "@perspective-dev/viewer/dist/css/pro.css";
import "@perspective-dev/viewer/dist/css/pro-light.css";
import "@perspective-dev/viewer/dist/css/pro-dark.css";

// Other themes
import "@perspective-dev/viewer/dist/css/solarized.css";
import "@perspective-dev/viewer/dist/css/monokai.css";
import "@perspective-dev/viewer/dist/css/vaporwave.css";

// ...
```

Alternatively, you may use `themes.css`, which bundles all default themes

```javascript
import "@perspective-dev/viewer/dist/css/themes.css";
```

If you choose not to bundle the themes yourself, they are available through
[CDN](https://cdn.jsdelivr.net/npm/@perspective-dev/viewer/dist/css/). These can
be directly linked in your HTML file:

```html
<link
    rel="stylesheet"
    crossorigin="anonymous"
    href="https://cdn.jsdelivr.net/npm/@perspective-dev/viewer/dist/css/pro.css"
/>
```

Note the `crossorigin="anonymous"` attribute. When including a theme from a
cross-origin context, this attribute may be required to allow
`<perspective-viewer>` to detect the theme. If this fails, additional themes are
added to the `document` after `<perspective-viewer>` init, or for any other
reason theme auto-detection fails, you may manually inform
`<perspective-viewer>` of the available theme names with the `.resetThemes()`
method.

```javascript
// re-auto-detect themes
viewer.resetThemes();

// Set available themes explicitly (they still must be imported as CSS!)
viewer.resetThemes(["Pro Light", "Pro Dark"]);
```

`<perspective-viewer>` will default to the first loaded theme when initialized.
You may override this via `.restore()`, or provide an initial theme by setting
the `theme` attribute:

```html
<perspective-viewer theme="Pro Light"></perspective-viewer>
```

or

```javascript
const viewer = document.querySelector("perspective-viewer");
await viewer.restore({ theme: "Pro Dark" });
```

## Custom Themes

The best way to write a new theme is to
[fork and modify an existing theme](https://github.com/perspective-dev/perspective/tree/master/rust/perspective-viewer/src/themes),
which are _just_ collections of regular CSS variables — Perspective's own themes
are plain `.css` files, with no preprocessor involved (the one exception is the
`Pro` family, whose three themes share one `light-dark()` palette).

`<perspective-viewer>` is not "themed" by default and will lack icons and label
text in addition to colors and fonts, so starting from an empty theme forces you
to define _every_ theme-able variable to get a functional UI.

### Icons and Translation

UI icons are defined by CSS variables provided by
[`@perspective-dev/viewer/dist/css/icons.css`](https://github.com/perspective-dev/perspective/blob/master/rust/perspective-viewer/src/themes/icons.css).
These variables must be defined for the UI icons to work - there are no default
icons without a theme.

UI text is also defined in CSS variables provided by
[`@perspective-dev/viewer/dist/css/intl.css`](https://github.com/perspective-dev/perspective/blob/master/rust/perspective-viewer/src/themes/intl.css),
and has identical import requirements. Some _example definitions_
(automatically-translated sans-editing) can be found
[`@perspective-dev/viewer/dist/css/intl/` folder](https://github.com/perspective-dev/perspective/tree/master/rust/perspective-viewer/src/themes/intl).

Importing the pre-built `themes.css` stylesheet as well as a custom theme will
define Icons and Translation globally as a side-effect. You can still customize
icons in this mode with rules (of the appropriate specificity), _but_ if you do
not still remember to define these variables yourself, your theme will not work
without the base `themes.css` package available.

### Shape, Type and Motion

Beyond colors, a theme can set the following. Each falls back to the built-in
value when unset.

| Variable                                                                                                | Applies to                                                                                                                  |
| ------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| `--psp--border-radius`, `--psp-control--border-radius`                                                  | Corner radius of panels and menus, and of controls                                                                          |
| `--psp--border-width`, `--psp-panel--border-width`                                                      | Border width of controls, and of floating menus                                                                             |
| `--psp-label--font-family`, `--font-size`, `--font-weight`                                              | UI labels, tabs and buttons                                                                                                 |
| `--psp-label--letter-spacing`, `--psp-label--text-transform`                                            | UI labels, tabs and buttons                                                                                                 |
| `--psp-label--<name>--subtitle`                                                                         | A second string after the label, where `<name>` is `group-by`, `split-by`, `sort`, `filter` or `no-table`                   |
| `--psp-label--subtitle--font-family`, `--font-weight`, `--font-size`, `--color`, `--gap`, `--transform` | Style of label subtitles                                                                                                    |
| `--psp-sidebar--background`                                                                             | Background of the settings sidebar                                                                                          |
| `--psp-icon--color`                                                                                     | Icons, in place of the text color `--psp--color`                                                                            |
| `--psp-inverted--background-color`, `--psp-inverted--color`                                             | Fill and text of a hovered, focused, pressed or open control, in place of `--psp--color` and `--psp--background-color`      |
| `--psp-layout--line-color`                                                                              | Separator lines between panels                                                                                              |
| `--psp-layout--padding`, `--psp-layout--line-width`                                                     | Space between a panel's border line and its contents, and the line's width; read from the viewer's own theme, not a panel's |
| `--psp-layout--gap`, `--psp-layout--border-radius`                                                      | Space between panels; above `0` each panel draws its own border with this corner radius, in the viewer theme's line color   |
| `--psp-panel-tab--background`, `--psp-panel-tab--color`                                                 | Panel tab fill and title; `--psp-panel-tab--selected--background` and `--selected--color` for the front tab of a stack      |
| `--psp--transition-duration`, `--psp--easing`                                                           | UI transitions                                                                                                              |
| `--psp-status-icon--animation-duration`, `--timing-function`                                            | The status indicator's update animation                                                                                     |
| `--psp-datagrid--header--color`, `--background`                                                         | Datagrid column headers                                                                                                     |
| `--psp-datagrid--header--border-color`, `--border-width`                                                | The rule beneath the Datagrid column headers                                                                                |
| `--psp-datagrid--header--font-family`, `--font-weight`                                                  | Datagrid column headers                                                                                                     |
| `--psp-datagrid--miter--gap`, `--psp-datagrid--miter--color`                                            | The gapped borders between Datagrid header groups                                                                           |
| `--psp-summary--value--font-family`, `--font-weight`                                                    | Summary tile values                                                                                                         |
| `--psp-summary--label--font-family`, `--font-weight`                                                    | Summary tile labels                                                                                                         |
| `--psp-summary--label--text-transform`, `--opacity`                                                     | Summary tile labels                                                                                                         |

### Chart Chrome

Chart axes, gridlines and labels are drawn on a canvas, so they are styled
through variables rather than CSS rules. Lengths are in `px`.

| Variable                                           | Default      | Effect                                                                            |
| -------------------------------------------------- | ------------ | --------------------------------------------------------------------------------- |
| `--psp-charts--gridline--width`                    | `1px`        | Gridline stroke; `0` hides gridlines                                              |
| `--psp-charts--gridline--dash`                     | `none`       | Dash pattern, e.g. `3 4`                                                          |
| `--psp-charts--gridline--cap`                      | `butt`       | `round` with a dash of `0 10` draws dots                                          |
| `--psp-charts--gridline--marks`                    | `none`       | `cross` draws a mark at each tick intersection instead                            |
| `--psp-charts--gridline--mark-size`                | `8px`        | Span of a mark                                                                    |
| `--psp-charts--axis-lines--width`                  | `1px`        | Axis line stroke                                                                  |
| `--psp-charts--axis-ticks--width`, `--length`      | `1px`, `5px` | Tick mark stroke and length                                                       |
| `--psp-charts--axis-labels--gap`                   | `3px`        | Gap between a tick mark and its label                                             |
| `--psp-charts--zero-line--color`, `--width`        | none, `1px`  | A line at zero on numeric axes                                                    |
| `--psp-charts--plot-frame--color`, `--width`       | none, `1px`  | A rectangle around the plot                                                       |
| `--psp-charts--crosshair--dash`                    | `4 4`        | Dash pattern of the hover crosshair                                               |
| `--psp-charts--label--font-family`                 | inherits     | Family for axis titles, legend headers and badges                                 |
| `--psp-charts--<role>--font-size`, `--font-weight` | varies       | `<role>` is `tick`, `axis-label`, `legend`, `legend-header`, `tooltip` or `badge` |

On a chart with one numeric axis, such as a bar chart, registration marks sit
between categories along the category axis, and are thinned as categories get
closer together.

Each chart also exposes its three canvas layers as
[parts](https://developer.mozilla.org/en-US/docs/Web/CSS/::part), bottom to top:
`gridlines`, `glyphs` and `chrome`. A theme can apply ordinary CSS to them, for
example a glow on the data or an entry animation:

```css
perspective-viewer [theme="My Theme"]::part(glyphs) {
    filter: drop-shadow(0 0 4px rgba(240, 135, 36, 0.55));
}
```

### Fonts

A theme that ships its own typeface should declare it with top-level
`@font-face` rules in the theme stylesheet. Charts render text in a Web Worker,
which only sees `@font-face` rules that are readable from the page: rules behind
an `@import`, or in a cross-origin stylesheet without CORS, are styled in the UI
but fall back to a default face in charts. Font files must be same-origin,
embedded as `data:` URIs, or served with CORS headers. The `Halation` theme
embeds its fonts this way.
