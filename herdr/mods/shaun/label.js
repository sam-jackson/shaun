// The tab-name rule, as the shaun-tabs mod's tab bar names a tab, so an
// agent's line in the Tasks panel reads the same as its tab.
// mods/shaun-tabs/main.js has the same code between the same markers: change
// both together (a mod can only import from its own folder). A shaun test
// checks they match.
//
// `tab` is a herdr TabInfo; `lead` is a PaneInfo, the tab's first agent pane
// or else its first pane (or, for an agent line, that agent's own pane).

// tab-name rule: begin
// Same as the agents mod: drops a status glyph, keeps a leading bracket or quote.
const clean = (s) => (s ?? "").replace(/^[^\p{L}\p{N}\p{Ps}\p{Pi}]+/u, "").replace(/^\[ [!.] \] /, "").trim();

// A tab Herdr named (unnamed, or after its program) follows its agent's live
// title, as the agents list does; a name the person gave stays.
function label(tab, lead) {
  const prog = lead?.program?.name;
  const base = tab.named ? tab.name : prog ?? "Terminal";
  if (!lead?.program?.agent) return base;
  const live = clean(lead.title);
  // clean() would strip a path's leading ~ or /: test the title with only its status glyph gone.
  const path = /^[~/]|^[A-Za-z]:\\/.test((lead.title ?? "").replace(/^[^\p{L}\p{N}~/]+/u, ""));
  const telling = live && live !== lead.terminal && live !== prog && !path && !live.includes("@") && live.toLowerCase() !== lead.program.key;
  return (tab.name === prog || !tab.named) && telling ? live : base;
}
// tab-name rule: end

export { clean, label };
