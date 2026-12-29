use crate::render::Style;
pub fn css(s: Style) -> String {
    let [
        paper,
        side,
        rule,
        ink,
        quiet,
        accent,
        selected,
        over,
        code,
        ok,
    ] = [
        [
            "#fffdf8", "#f4f0e7", "#ded9ce", "#302d28", "#676055", "#a03922", "#eedacf", "#eae5da",
            "#f4f1e9", "#346447",
        ],
        [
            "#fcfdff", "#eff3f8", "#d9e0eb", "#252d3d", "#576377", "#3059ac", "#d9e5fa", "#e4eaf2",
            "#eef2f8", "#206454",
        ],
        [
            "#1c1f25", "#16191e", "#373d46", "#dce0e7", "#acb4c2", "#f6bd86", "#49372d", "#2e3541",
            "#252a33", "#99c9b4",
        ],
    ][s.theme];
    let fs = s.size;
    let blue = if s.theme == 2 { "#94c6ff" } else { "#175fb5" };
    let heading = fs + 6;
    let mono = (fs - 2).max(13);
    format!(
        r#"
window.reader, .dialog-area {{background:{paper}; color:{ink};font-family:system-ui,"Noto Sans CJK SC",sans-serif;font-size:14px;}}
.reader button, .dialog-area button {{background:none; box-shadow:none;text-shadow:none;border:0;color:inherit;padding:5px 7px;min-height:21px;min-width:19px;border-radius:7px;}}
.reader button:hover,.dialog-area button:hover,.reader button:checked {{background:{over};}}
.reader button:disabled{{opacity:.38;}}
.reader button:focus-visible {{outline:2px solid {accent};outline-offset:-1px;}}
.reader .active, .reader .active:hover, .reader .active image, .dialog-area .primary, .reader .primary {{background:{selected};color:{accent};font-weight:600;}}
.reader separator{{background:{rule};min-height:1px;}}
.reader .sidebar,.reader .brand {{background:{side};border-right:1px solid {rule};}}
.reader .brand {{padding:0 12px;min-height:56px;}}
.reader .logo {{color:{accent};font-size:20px;font-family:"Noto Serif CJK SC",serif;font-weight:700;letter-spacing:1px;}}
.reader .head {{background:{paper};border-bottom:1px solid {rule};padding:0 10px;min-height:55px;}}
.reader .nav {{padding:10px;}}
.reader .nav button {{min-height:26px;}}
.reader .nav button image {{color:{quiet};}}
.reader .nav button.active image {{color:{accent};}}
.reader .nav button.moving {{opacity:0.45;}}
.reader .nav button.drop-here,.reader .nav button.drop-here:hover {{background:{selected};color:{accent};outline:1px solid {accent};outline-offset:-2px;}}
.reader .nav button.drop-here image {{color:{accent};}}
.reader .outline {{background:{paper};}}
.reader .outline-title {{color:{quiet};font-weight:600;font-size:13px;}}
.reader .outline button {{padding:5px 8px;font-size:13px;border-radius:0 6px 6px 0;}}
.reader .outline button.active {{box-shadow:inset 2px 0 {accent};}}
.reader .outline .grip {{background:linear-gradient(to right,transparent 5px,{rule} 5px,{rule} 6px,transparent 6px);}}
.reader .outline .grip box {{background:{rule};border-radius:3px;}}
.reader .outline .grip:hover box,.reader .outline .grip:active box {{background:{accent};}}
.reader .quiet,.reader .meta,.reader .foot {{color:{quiet};font-size:12px;}}
.reader .foot {{border-top:1px solid {rule};padding:10px 18px;}}
.reader .status {{color:{ok};}}
.reader .problem {{color:{accent};font-weight:bold;}}
.reader .hint {{padding:12px 15px;}}
.reader .title {{font-weight:700;font-size:{heading}px;}}
.reader .answer {{padding:24px 0;border-bottom:1px solid {rule};font-size:{fs}px;}}
.reader .answer button {{font-size:13px;}}
.reader .answer .heading {{padding:0;font-weight:bold;font-size:{heading}px;}}
.reader .heading:hover {{background:none;color:{accent};}}
.reader .actions {{color:{quiet};opacity:0;}}
.reader .answer:hover .actions,.reader .answer:focus-within .actions {{opacity:1;}}
.reader .prose {{line-height:1.27;}}
.reader .quote {{color:{quiet};border-left:3px solid {rule};padding-left:12px;}}
.reader .codebox {{background:{code};border-radius:11px;padding:6px 16px 14px;}}
.reader .codebox .meta {{border-bottom:1px solid {rule};padding-bottom:4px;}}
.reader .source {{font-family:"JetBrains Mono","DejaVu Sans Mono",monospace;font-size:{mono}px;line-height:1.16;}}
.reader .mathline, .reader .mathline text {{background:transparent;color:{ink};font-size:{fs}px;}}
.reader separator.fraction-bar {{background:{ink};}}
.reader .boxed-math {{border:1px solid {ink};padding:4px 8px;}}
.reader .cell {{border-bottom:1px solid {rule};padding:7px 12px;}}
.reader .thead {{background:{code};font-weight:700;}}
.reader popover contents {{background:{paper};color:{ink};}}
.reader label link,.reader label link:visited {{color:{blue};text-decoration:underline;}}
.reader selection,.dialog-area selection {{background:{selected};color:{accent};}}
.reader .swatch {{min-width:15px;min-height:15px;padding:1px;border-radius:50%;border:1px solid {quiet};margin:0 4px;}}
.reader .warm,.reader .warm:hover {{background:#f1e4cd;color:#252933;}}
.reader .cool,.reader .cool:hover {{background:#e5eefc;color:#252933;}}
.reader .night,.reader .night:hover {{background:#2c303a;color:#faf5ea;}}
.reader .chosen {{outline:1px solid {accent};outline-offset:2px;}}
.reader .select-menu {{background:{paper};border:1px solid {rule};border-radius:10px;padding:3px;box-shadow:0 3px 9px alpha({ink},0.12);font-size:13px;}}
.reader .referenced {{background:{selected};color:{accent};}}
.reader .ask {{color:{accent};font-weight:600;font-size:13px;}}
.reader .chat {{background:{side};color:{ink};border-left:1px solid {rule};padding:12px;}}
.reader .chat-head {{padding:0 1px 5px;}}
.reader .chat-title {{font-weight:700;font-size:16px;}}
.reader .chat-tabs button,.reader .chat-head button {{font-size:13px;}}
.reader .chat-body {{padding:4px 5px 8px;}}
.reader .chat-question {{font-weight:650;font-size:15px;}}
.reader .chat .citation {{background:{paper};padding:9px 11px;}}
.reader .chat .citation:hover {{background:{over};}}
.reader .chat .chip {{background:{side};padding:2px 4px 2px 9px;border-radius:6px;font-size:13px;}}
.reader .chat .composer {{padding:9px;background:{paper};border:1px solid {rule};border-radius:12px;}}
.reader .composer:focus-within {{border-color:{accent};}}
.reader .composer textview, .reader .composer textview text,.reader .chat entry {{background:{paper};color:{ink};caret-color:{ink};}}
.reader .composer .placeholder {{color:{quiet};}}
.reader .composer menubutton {{font-size:13px;}}
.reader .chat button.send {{background:{accent};color:{paper};padding:5px 16px;font-weight:600;}}
.reader .chat button.send:hover {{background:mix({accent},{ink},0.18);}}
.reader .empty {{font-size:16px;color:{quiet};}}
.reader .empty .title{{color:{ink};font-size:24px;}}
.dialog-area textview,.dialog-area textview text,.dialog-area entry {{background:{code};color:{ink};font-size:{fs}px;caret-color:{ink};}}
"#
    )
}
