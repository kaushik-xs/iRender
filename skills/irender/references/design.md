# Design: good and bad pairs

A page that validates can still look unconsidered. These pairs are the usual difference.
Check a page with `irender validate page.yaml --ui-kit --design`: it warns about text with
too little contrast, spacing off the 4px scale, more than six text sizes, and long runs of
cards that are all alike. Fix those warnings as you would any other.

## Pick a style, then leave the type alone

Bad: a font, a size and a weight on every heading and paragraph.

```yaml
- { type: element, props: { tag: h2 }, style: { font-family: Georgia, font-size: 31, font-weight: 600 }, children: [ { type: text, props: { value: Our rooms } } ] }
- { type: text, props: { value: Six rooms by the water. }, style: { font-size: 17, color: "#888" } }
```

Good: a style for the page, and the kit's headings and text variants.

```yaml
theme: { options: { style: { default: editorial }, palette: { default: stone } } }
# …
- { type: ui-heading, props: { level: 2, text: Our rooms } }
- { type: ui-text, props: { variant: lead, text: Six rooms by the water. } }
```

The styles are `editorial`, `warm-minimal`, `soft-depth`, `crisp` and `bold`. Each sets the
fonts, corners, borders, shadows, card style, spacing and text size together. Use the
`palette` option for the colours. Hand-set sizes only where a page needs a display size,
such as a hero title, and keep them few: four or five sizes on a page, not ten.

## Tokens, not literal colours

Bad: grey text on a grey panel, which reads at under 4.5:1 and breaks in dark mode.

```yaml
style: { background: "#f4f4f5" }
children: [ { type: text, props: { value: Last updated today }, style: { color: "#a1a1aa", font-size: 12 } } ]
```

Good: the theme's pairs, made to be read together in both modes.

```yaml
style: { background: $color.surface }
children: [ { type: ui-text, props: { variant: muted, text: Last updated today } } ]
```

## Spacing on the scale

Bad: `padding: 13px 18px`, `gap: 22`, `margin-top: 7`. Neighbouring blocks never quite line
up.

Good: 4, 8, 12, 16, 24, 32, 48, 64 (and 2, 6, 10, 14 for small steps), or `$space.*`. Use
more space between sections than inside them, for example `padding: "72px 0"` around a
section and `gap: 16` inside it.

## Vary what repeats

Bad: nine `ui-card`s in a row with the same props, so nothing leads.

Good: three to six features in a `ui-feature-grid`, or a `ui-bento` whose first item is
larger and whose items differ in tone or picture.

```yaml
- type: ui-bento
  props: { columns: 3, rowHeight: 200 }
  children:
    - { type: ui-bento-item, props: { colSpan: 2, rowSpan: 2, image: media/app.png, title: See the whole week } }
    - { type: ui-bento-item, props: { tone: primary, title: 14 hours saved a month } }
    - { type: ui-bento-item, props: { tone: muted, title: Works on any phone } }
```

## One clear first screen

Bad: a card with a title and four buttons of the same weight.

Good: a `ui-hero` with an eyebrow, one title that says what it is, a description of one
or two sentences, a primary action and at most one quieter one (`variant: outline`).

## Pictures, or a drawn background, not an empty box

Bad: a grey `element` with a fixed height where a picture should go.

Good: a `ui-image` with a `ratio` and `alt`. While the picture doesn't exist yet, give it a
`prompt` that describes it, so a host can fill it in. For a background, use a `ui-pattern`
(a dither, halftone dots, a mesh or grain) in the theme's colours.

## Motion that serves the reading

Bad: a different `ui-reveal` effect on every block, and parallax on everything.

Good: one effect for the page, a `stagger` on grids so items arrive in order, and parallax
on one or two pictures. The kit holds all of it still for readers who prefer less motion.

Bad: `transition: transform .3s ease-in-out` on a thing that moves, or a bounce on everything.

Good: the theme's springs in pairs, `transform $motion.duration.snappy $motion.ease.snappy` for
small things sliding or turning into place, `bounce` only for something that lands (a toggle,
a dropped card), `soft` for big panels; plain easing for fades and colours.
