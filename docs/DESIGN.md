# How Pulse looks

Pulse belongs to a family of apps with Drift (a browser) and View (a file and photo viewer). They share one look. This page says what it is, and where Pulse goes its own way. The values are in `crates/tm-app/ui/theme.slint`.

## What the family shares

- The window is one quiet, pure grey: title bar, side list and the strip of controls. The content sits on one panel a shade off it, with a rounded corner and a hairline. There are no cards inside cards.
- Lines and grey fills are the text colour at a few percent, so they look right on either grey.
- The selected line in a side list is a grey fill with text in weight 500. It isn't tinted and has no coloured mark beside it. With high contrast on, it also gets an outline in the text colour, and so do grey buttons, drop-downs, switches that are off and the Overview's readings. Hairlines get stronger.
- Buttons are a grey fill with no edge. A filled button, and a switch that is on, use the text colour.
- The accent is rare. It shows selected rows in a table and where the keyboard is.
- Dark text is #ececec rather than white. Small labels are dimmer, and weight 600 is kept for names of pages and dialogs.
- Lines are 30 to 36px high with 6 to 10px corners. Things fade in 130ms and move in 200ms.

## What is Pulse's own

- Data uses the accent: graphs, meters and the tiles behind busy values. That is what a task manager is for, and the grey around it lets it stand out.
- Tiles start from nothing, so a table at rest is nearly plain and a busy process shows at once.
- Totals for the computer stand over the column titles, in the text colour. The titles share one line below them.
- Meters and graphs don't glide to a new reading. Readings change every second, so a glide would redraw for a fifth of the time.

## Layout

| Part | Size |
| --- | --- |
| Page bar: the page's name, then its controls | 52px |
| Side list line | 34px, 36px apart |
| Table header with totals | 46px |
| Table header without totals | 34px |
| Table line | 32px in Processes, 34px in Services, 40px in Startup apps |
| Side panel with details | 320px |
| Settings line | 52px or more, in a column up to 760px wide |
| Line under a table | 30px |
| Corners: panel, cards, menus / controls and lines | 10px / 6px |

A page is a `PageBar` over a `Panel`. A table fills its panel to the edges, with a `StatusBar` under it. Until someone resizes a column, the columns shrink to fit the list, so opening the details doesn't make it scroll sideways. When that isn't enough, the columns that the details also show are hidden. Details open inside the panel behind a hairline, in a `SidePanel`. Settings and insights are a `Group`: a small dim heading over one card, with hairlines between its lines. Readings on the Overview are grey fills straight on the panel, with no edge.

A dialog is one flat card. A tinted warning icon stands beside the title when the action can lose work, and the buttons are at the bottom right.

## References

Drift and View come first. For what they don't answer:

- [A table with a details panel](https://madegooddesigns.com/inspiration/img/ui/974933fe733a-mw15gdr8.webp): the selected row stays marked while its details are open.
- [A report page](https://madegooddesigns.com/inspiration/img/ui/d00eb9c05a2c-mvtyw5aq.webp): the names of a graph's lines sit beside its title, so the graph can be taller.
- [A side list in plain greys](https://madegooddesigns.com/inspiration/img/ui/f2d8f7555992-mw7cyyw1.webp): a neutral fill is enough to mark the current page.
- Windows' own Task Manager: totals over the column titles, and a list of devices with a small graph each.
- [A settings page](https://madegooddesigns.com/inspiration/ui/settings-web-monochrome-e2adbb9f2c8a): lines in one group with hairlines between them, and switches filled with the text colour.
- [A confirm dialog](https://madegooddesigns.com/inspiration/ui/confirm-dialog-web-monochrome-5c5078695822) and [a delete dialog](https://madegooddesigns.com/inspiration/ui/delete-confirm-typed-web-monochrome-acda30764d3c): the tinted icon beside the title, and buttons at the right with no band behind them.
- [A page of figures](https://madegooddesigns.com/inspiration/ui/analytics-charts-web-monochrome-b7f384dc89f4): a small label over a large figure, with the graph below.

UI references by Made Good Designs.
