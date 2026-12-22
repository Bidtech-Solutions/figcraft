//! Prototype as one HTML file (#2886): `file.exportPrototypeHtml` makes a page whose screens are
//! the frames and whose click interactions are links, and says what it left out.

use base64::Engine as _;
use figcraft_doc::NodeId;
use serde_json::{Value, json};

use crate::Session;
use crate::components::tests::{ex, idv};

fn html_of(r: &Value) -> String {
    String::from_utf8(base64::engine::general_purpose::STANDARD.decode(r["data"].as_str().unwrap()).unwrap()).unwrap()
}

/// Where the flows of the page on screen start.
fn flow_starts(s: &Session) -> Vec<NodeId> {
    let ds = s.ds().unwrap();
    match &ds.doc.node(ds.page).unwrap().kind {
        figcraft_doc::NodeKind::Page { flows, .. } => flows.iter().map(|f| f.start).collect(),
        _ => vec![],
    }
}

/// The `<section>` of screen `i`.
fn screen(html: &str, i: usize) -> &str {
    let at = html.find(&format!("<section id=\"s{i}\"")).unwrap();
    &html[at..at + html[at..].find("</section>").unwrap()]
}

#[test]
fn clicks_become_links_between_screens_and_the_rest_is_reported() {
    let mut s = Session::new();
    let a = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 200, "name": "Home"})));
    let b = idv(&ex(&mut s, "frame.create", json!({"x": 200, "y": 0, "width": 100, "height": 200, "name": "Details"})));
    let go = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 10, "width": 20, "height": 20, "parent": a, "name": "Go <on>"})));
    let back = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 10, "width": 20, "height": 20, "parent": b})));
    let bad = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 50, "width": 20, "height": 20, "parent": b})));
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": go, "actions": [{"type": "navigate", "dest": b}, {"type": "openUrl", "url": "https://example.com"}]}),
    );
    ex(&mut s, "proto.interaction.add", json!({"id": back, "action": {"type": "back"}}));
    ex(&mut s, "proto.interaction.add", json!({"id": bad, "action": {"type": "openUrl", "url": "javascript:alert(1)"}}));
    ex(&mut s, "proto.interaction.add", json!({"id": a, "trigger": {"type": "keyPress", "key": "Space"}, "action": {"type": "navigate", "dest": b}}));
    // The flow starts at the second screen instead of where wiring started one.
    ex(&mut s, "proto.flow.remove", json!({"start": a}));
    ex(&mut s, "proto.flow.add", json!({"start": b}));

    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    assert_eq!(r["frames"], 2);
    let html = html_of(&r);
    let (home, details) = (screen(&html, 0), screen(&html, 1));
    assert!(home.contains("href=\"#s1\""), "the click navigates to the other screen");
    assert!(home.contains("Go &lt;on&gt;") && !html.contains("<on>"), "layer names are escaped");
    assert!(details.contains("if(history.state)history.back()"), "back only goes back to a screen the prototype showed");
    assert!(!html.contains("javascript:alert"), "only web links leave the prototype");
    assert!(details.contains("class=\"s start\""), "the flow's start shows first");
    assert!(html.find("id=\"s1\"").unwrap() > html.find("id=\"s0\"").unwrap(), "the start screen comes last, after the screens that hide it");
    assert!(home.contains("data:image/png;base64,"), "the screen's image is inside the file");
    let warnings = r["warnings"].to_string();
    assert!(!warnings.contains("Key/Gamepad") && warnings.contains("http") && !warnings.contains("after its first"), "{warnings}");
    assert!(home.contains("Go &lt;on&gt;") && html.contains("\"go\":\"https://example.com\""), "both of a click's links play, in order");
    assert!(home.contains("<a hidden data-key=\":SPACE\" href=\"#s1\""), "the space key goes to the other screen: {home}");
}

#[test]
fn every_action_of_an_interaction_plays_in_order_and_pointer_triggers_wait_their_delay() {
    let mut s = Session::new();
    let home = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 100, "name": "Home"})));
    let next = idv(&ex(&mut s, "frame.create", json!({"x": 200, "y": 0, "width": 100, "height": 100, "name": "Next"})));
    let menu = idv(&ex(&mut s, "frame.create", json!({"x": 400, "y": 0, "width": 50, "height": 40, "name": "Menu"})));
    let layer = |s: &mut Session, y: i64, name: &str| {
        idv(&ex(s, "shape.rectangle", json!({"x": 10, "y": y, "width": 20, "height": 20, "parent": home, "name": name})))
    };
    let (both, late, peek) = (layer(&mut s, 5, "Both"), layer(&mut s, 35, "Late"), layer(&mut s, 65, "Peek"));
    ex(&mut s, "proto.interaction.add", json!({"id": both, "actions": [{"type": "navigate", "dest": next}, {"type": "openOverlay", "dest": menu}]}));
    ex(&mut s, "proto.interaction.add", json!({"id": late, "trigger": {"type": "mouseEnter"}, "delayMs": 400, "dest": next}));
    ex(&mut s, "proto.interaction.add", json!({"id": peek, "trigger": {"type": "onHover"}, "dest": next, "transition": {"type": "dissolve"}}));
    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    let warnings = r["warnings"].to_string();
    for w in ["after its first", "delays", "transitions while hovering"] {
        assert!(!warnings.contains(w), "{w}: {warnings}");
    }
    let html = html_of(&r);
    let home_html = screen(&html, 0);
    assert!(html.contains("[{\"go\":\"#s1\"},{\"go\":\"ov:0\"}]"), "the click goes to Next, then opens the menu over it");
    assert!(home_html.contains("<a data-enter=\"#s1\" data-enter-w=\"400\""), "{home_html}");
    assert!(home_html.contains("<a data-hover=\"#s1\" data-hover-t=\"0\" data-hover-r=\"0\""), "{home_html}");
}

#[test]
fn key_and_gamepad_presses_and_releases_are_links_the_page_follows() {
    let mut s = Session::new();
    let home = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 100, "name": "Home"})));
    let next = idv(&ex(&mut s, "frame.create", json!({"x": 200, "y": 0, "width": 100, "height": 100, "name": "Next"})));
    let key = |s: &mut Session, trigger: Value, hold: u32| {
        ex(
            s,
            "proto.interaction.add",
            json!({"id": home, "trigger": trigger, "delayMs": hold, "action": {"type": "navigate", "dest": next}, "transition": {"type": "dissolve"}}),
        );
    };
    key(&mut s, json!({"type": "keyPress", "key": "Shift+ArrowRight"}), 0);
    key(&mut s, json!({"type": "keyPress", "key": "Gamepad A"}), 800);
    key(&mut s, json!({"type": "keyRelease", "key": "k"}), 300);
    ex(&mut s, "variable.createCollection", json!({"name": "State"}));
    ex(&mut s, "variable.create", json!({"collection": "State", "name": "n", "type": "number", "value": 0}));
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": home, "trigger": {"type": "keyPress", "key": "Ctrl+Alt+1"}, "action": {"type": "setVariable", "variable": "n", "expression": "n + 1"}}),
    );
    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    assert!(!r["warnings"].to_string().contains("Key/Gamepad"), "{}", r["warnings"]);
    let html = html_of(&r);
    let home_html = screen(&html, 0);
    assert!(home_html.contains("<a hidden data-key=\"s:ARROWRIGHT\" href=\"#s1\""), "a combination, with its transition: {home_html}");
    assert!(home_html.contains("<a hidden data-key=\":GAMEPAD A\" data-hold=\"800\" href=\"#s1\""), "a controller button held: {home_html}");
    assert!(home_html.contains("<a hidden data-key=\":K\" data-up data-hold=\"300\" href=\"#s1\""), "a release after a hold: {home_html}");
    assert!(
        home_html.contains("<a hidden data-key=\"ca:1\" href=\"#\" role=\"button\" data-run=\""),
        "a key that sets a variable runs its program: {home_html}"
    );
    let dissolve = &home_html[home_html.find("data-key=\"s:ARROWRIGHT\"").unwrap()..];
    assert!(dissolve[..dissolve.find('>').unwrap()].contains("data-t="), "{dissolve}");
    assert!(html.contains("addEventListener('gamepadconnected'"), "the page polls controllers");
}

#[test]
fn mouse_enter_leave_and_hover_follow_the_pointer() {
    let mut s = Session::new();
    let a = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 200})));
    let b = idv(&ex(&mut s, "frame.create", json!({"x": 200, "y": 0, "width": 100, "height": 200})));
    let enter = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 10, "width": 20, "height": 20, "parent": a})));
    let leave = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 50, "width": 20, "height": 20, "parent": a})));
    let hover = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 90, "width": 20, "height": 20, "parent": a})));
    let web = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 10, "width": 20, "height": 20, "parent": b})));
    ex(&mut s, "proto.interaction.add", json!({"id": enter, "trigger": {"type": "mouseEnter"}, "action": {"type": "navigate", "dest": b}}));
    ex(&mut s, "proto.interaction.add", json!({"id": enter, "action": {"type": "openUrl", "url": "https://example.com/click"}}));
    ex(&mut s, "proto.interaction.add", json!({"id": leave, "trigger": {"type": "mouseLeave"}, "action": {"type": "back"}}));
    ex(&mut s, "proto.interaction.add", json!({"id": hover, "trigger": {"type": "onHover"}, "action": {"type": "navigate", "dest": b}}));
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": web, "trigger": {"type": "mouseEnter"}, "action": {"type": "openUrl", "url": "https://example.com/?a=1&b=2"}}),
    );
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": web, "trigger": {"type": "mouseLeave"}, "action": {"type": "openUrl", "url": "javascript:alert(1)"}}),
    );

    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    let html = html_of(&r);
    let (home, details) = (screen(&html, 0), screen(&html, 1));
    assert!(
        home.contains("<a data-enter=\"#s1\" href=\"https://example.com/click\" target=\"_blank\""),
        "a layer's click and mouse enter share its hotspot: {home}"
    );
    assert!(home.contains("<a data-leave=\"back\""), "mouse leave goes back, without a click link");
    assert!(home.contains("<a data-hover=\"#s1\""), "while hovering shows the other screen");
    assert!(details.contains("data-enter=\"https://example.com/?a=1&amp;b=2\""), "web links on mouse enter, escaped");
    assert!(!details.contains("data-leave") && !html.contains("javascript:alert"), "only web links leave the prototype");
    for js in ["pointermove", "pointerleave", "dataset", "classList.add('hov')", "a:not([href]){pointer-events:none}"] {
        assert!(html.contains(js), "the script follows the pointer: {js}");
    }
    let warnings = r["warnings"].to_string();
    for w in ["While hovering", "Mouse enter", "Mouse leave"] {
        assert!(!warnings.contains(w), "{w} is exported: {warnings}");
    }
    assert!(warnings.contains("http"), "{warnings}");
}

/// A browser just big enough for the exported script: screens are 100 by 100 at the origin, so a
/// hotspot's percentages are its pixels, and a click goes to the top-most hotspot under it that the
/// page's style lets take pointer events. `PAGE` holds the page without its script, `SCRIPT` the script.
const STUB: &str = r#"
const listeners = (o) => { o.l = {}; o.addEventListener = (t, f) => (o.l[t] = o.l[t] || []).push(f); o.fire = (t, e) => (o.l[t] || []).forEach((f) => f(e)); return o; };
const classes = (init) => { const s = new Set(init); return { add: (c) => s.add(c), remove: (c) => s.delete(c), contains: (c) => s.has(c) }; };
const sections = {};
const screenBox = () => ({ left: 0, top: 0, right: 100, bottom: 100 });
for (const m of PAGE.matchAll(/<section id="(s\d+)" class="([^"]*)"(.*?)<\/section>/g)) {
  // A scrolling screen: its box is the screen, its content as wide and as tall as its aspect ratio
  // says, moved up by the box's `scrollTop`.
  const c = m[3].match(/<div class="c" style="[^"]*aspect-ratio:([\d.]+)\/([\d.]+)/);
  const box = c && { scrollTop: 0, getBoundingClientRect: screenBox };
  const tall = c ? (100 * +c[2]) / +c[1] : 100;
  const anchors = [...m[3].matchAll(/<a([^>]*)>/g)].map((t) => {
    const attr = (n) => { const v = t[1].match(new RegExp(' ' + n + '="([^"]*)"')); return v && v[1].replace(/&amp;/g, '&'); };
    const pc = (n) => +t[1].match(new RegExp(n + ':([\\d.]+)%'))[1];
    const a = { href: attr('href'), name: attr('aria-label'), dataset: {} };
    for (const d of t[1].matchAll(/ data-([a-z-]+)(?:="([^"]*)")?/g)) a.dataset[d[1].replace(/-(\w)/g, (_, c) => c.toUpperCase())] = d[2] === undefined ? '' : d[2].replace(/&amp;/g, '&');
    a.hash = a.href;
    a.closest = () => a;
    a.matches = (sel) => sel === '[href^="' + '#s"]' && !!a.href && a.href.startsWith('#s');
    const [x, y, w, h] = [pc('left'), pc('top'), pc('width'), pc('height')];
    const top = () => (y * tall) / 100 - (box ? box.scrollTop : 0);
    a.getBoundingClientRect = () => ({ left: x, top: top(), right: x + w, bottom: top() + (h * tall) / 100 });
    return a;
  });
  sections[m[1]] = {
    id: m[1],
    classList: classes(m[2].split(' ')),
    querySelectorAll: (sel) => (sel === 'a[data-after]' ? anchors.filter((a) => a.dataset.after !== undefined) : anchors),
    querySelector: (s) => (s === '.v' ? box : null),
    getBoundingClientRect: screenBox,
    box,
  };
}
const opened = [];
let entries = [{ hash: '', state: null }], at = 0;
const win = listeners({});
global.addEventListener = win.addEventListener;
// `hashchange` comes later, as a task of its own: here only at the next check, after any pointer
// events in between.
let changed = 0;
const settle = () => { for (; changed > 0; changed--) win.fire('hashchange', {}); };
global.location = {
  get hash() { return entries[at].hash; },
  set hash(v) { entries = entries.slice(0, at + 1); entries.push({ hash: v, state: null }); at++; changed++; },
  set href(v) { opened.push(v); },
};
global.history = { get state() { return entries[at].state; }, replaceState: (s) => (entries[at].state = s), back: () => { if (at > 0) { at--; changed++; } } };
// A new tab without a click: the browser opens it, or blocks it as a pop-up and returns null.
let blocked = false;
global.open = (u) => (blocked ? null : (opened.push('tab:' + u), {}));
global.matchMedia = () => ({ matches: false });
const all = Object.values(sections);
global.document = listeners({
  body: { classList: classes() },
  documentElement: listeners({}),
  querySelector: (s) =>
    s === '.start' ? all.find((x) => x.classList.contains('start')) : s === '.s:target' ? sections[location.hash.slice(1)] || null : sections[s.slice(1)],
  querySelectorAll: () => [],
});
eval(SCRIPT);
const visible = () => all.find((x) => x.classList.contains('hov')) || sections[location.hash.slice(1)] || document.querySelector('.start');
const shown = () => (document.body.classList.contains('h') ? visible().id + ' (hover)' : location.hash || 'start');
const mouse = { pointerType: 'mouse' }, touch = { pointerType: 'touch' };
const move = (x, y, e = mouse) => document.fire('pointermove', { ...e, clientX: x, clientY: y });
const takesClicks = (a) => a.href || !PAGE.includes('.s a:not([href]){pointer-events:none}');
const clickAt = (x, y) => {
  const r = (a) => a.getBoundingClientRect();
  const top = visible().querySelectorAll().filter((a) => takesClicks(a) && x >= r(a).left && x < r(a).right && y >= r(a).top && y < r(a).bottom).pop();
  document.fire('click', { target: top || { closest: () => null }, preventDefault() {} });
};
const check = (what, got, want) => { if (got !== want) { console.error(what + ': got ' + got + ', want ' + want); process.exit(1); } settle(); };
const restart = (hash) => { entries = [{ hash, state: null }]; at = 0; changed = 1; settle(); };

move(10, 10);
check('hovering shows its screen', shown(), 's1 (hover)');
move(12, 12);
check('the hidden hotspot is not left while the pointer stays in its place', shown(), 's1 (hover)');
check('hovering makes no history entry', entries.length, 1);
move(30, 30);
check('leaving its place returns, then its mouse leave fires', shown(), '#s2');
check('mouse leave marks its entry', history.state.i, 1);
check('the hover screen\'s own hotspots are not left', entries.length, 2);

restart('');
move(10, 10);
document.documentElement.fire('pointerleave', mouse);
check('leaving the window also leaves the hotspot', shown(), '#s2');

restart('');
move(50, 10);
check('mouse enter navigates', shown(), '#s1');
move(50, 50);
check('mouse enter goes back to a screen the prototype showed', shown(), 'start');

restart('#s1');
move(50, 50);
move(10, 10);
move(30, 30);
check('back never leaves the prototype at the start of its history', shown(), '#s1');
check('nothing opened', opened.length, 0);

restart('');
move(50, 80);
move(51, 81);
check('the screen change is not a mouse leave: its back stays undone', shown(), '#s1');
check('one entry', entries.length, 2);

restart('');
move(15, 55, touch);
check('a touch does not hover', shown(), 'start');
clickAt(15, 55);
check('a click passes the hover-only layer on top to the clicking one below', shown(), '#s1');

restart('');
move(15, 55);
check('the top-most layer that hovers shows its screen, past one on top that only leaves', shown(), 's2 (hover)');
move(25, 65);
check('leaving the hovering layer returns', shown(), 'start');
move(35, 75);
check('the layer on top enters and leaves too', shown(), '#s2');

restart('');
move(80, 80);
check('a web link on mouse enter', opened.join(), 'https://example.com/?a=1&b=2');

restart('');
move(25, 10);
move(15, 10);
check('a Back with nowhere to go does not stop the hover it moved onto', shown(), 's1 (hover)');

restart('#s0');
move(15, 15);
check('hovering over a screen the history is on', shown(), 's1 (hover)');
move(5, 5);
check('a link to the screen under the hover screen shows it', shown(), '#s0');
check('without a second entry for it', entries.length, 1);

restart('');
move(15, 15);
move(5, 5);
check('a link to the start screen under a hover screen, opened without a fragment, shows it', shown(), 'start');
check('without an entry for it', entries.length, 1);

for (const block of [false, true]) {
  restart('');
  opened.length = 0;
  blocked = block;
  move(80, 20);
  check(block ? 'a blocked new tab opens the link here' : 'a new tab on mouse enter', opened.join(), block ? 'https://example.com/new' : 'tab:https://example.com/new');
}
blocked = false;

const withHistory = () => { restart(''); entries.push({ hash: '#s0', state: { i: 1 } }); at = 1; changed = 1; settle(); };
for (const before of [restart, withHistory]) {
  before('');
  const was = shown();
  move(15, 15);
  check('hovering', shown(), 's1 (hover)');
  clickAt(15, 15);
  check('a clicked Back on a hover screen returns to the screen under it', shown(), was);
  check('without leaving it in history', at, entries.length - 1);
}
withHistory();
move(16, 4);
move(16, 5);
check('a mouse enter Back on a hover screen returns to the screen under it', shown(), '#s0');
check('and stays on its entry', at, 1);

// `s3` scrolls: 170 tall in a box 100 tall, a hover hotspot at 150 to 170, below the box.
restart('#s3');
move(50, 160);
check('a hotspot scrolled out of view does not hover where it would be', shown(), '#s3');
move(50, 60);
sections.s3.box.scrollTop = 100;
document.fire('scroll', {});
check('scrolling it under a still pointer hovers it', shown(), 's0 (hover)');
move(50, 95);
check('its hover ends where it leaves the box, not where the hotspot would go on', shown(), '#s3');
console.log('ok');
"#;

#[test]
fn hover_triggers_play_in_the_page_script() {
    let mut s = Session::new();
    let a = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 100})));
    let b = idv(&ex(&mut s, "frame.create", json!({"x": 200, "y": 0, "width": 100, "height": 100})));
    let c = idv(&ex(&mut s, "frame.create", json!({"x": 400, "y": 0, "width": 100, "height": 100})));
    let layer = |s: &mut Session, parent: NodeId, x: i64, y: i64, name: &str| {
        idv(&ex(s, "shape.rectangle", json!({"x": x, "y": y, "width": 20, "height": 20, "parent": parent, "name": name})))
    };
    // A screen that scrolls down to a hover hotspot below its edge.
    let d = idv(&ex(&mut s, "frame.create", json!({"x": 600, "y": 0, "width": 100, "height": 100})));
    ex(&mut s, "node.set", json!({"ids": [d], "props": {"overflow": "vertical"}}));
    let below = layer(&mut s, d, 40, 150, "below");
    ex(&mut s, "proto.interaction.add", json!({"id": below, "trigger": {"type": "onHover"}, "dest": a}));
    // Without a flow the prototype starts at the first screen.
    ex(&mut s, "proto.flow.remove", json!({"start": d}));
    let (hover, enter, tap) = (layer(&mut s, a, 0, 0, "hover"), layer(&mut s, a, 40, 0, "enter"), layer(&mut s, a, 0, 40, "tap"));
    // Above the clicking `tap`, a layer that only leaves.
    let cover = layer(&mut s, a, 10, 50, "cover");
    let (web, bounce) = (layer(&mut s, a, 70, 70, "web"), layer(&mut s, a, 40, 70, "bounce"));
    let noback = layer(&mut s, a, 20, 0, "noback");
    let newtab = layer(&mut s, a, 70, 10, "newtab");
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": newtab, "trigger": {"type": "mouseEnter"}, "action": {"type": "openUrl", "url": "https://example.com/new"}}),
    );
    let (leave, back) = (layer(&mut s, b, 0, 0, "leave"), layer(&mut s, b, 40, 40, "back"));
    // Inside where `hover` is, on its hover screen: a link back to the screen under it.
    let home = idv(&ex(&mut s, "shape.rectangle", json!({"x": 2, "y": 2, "width": 6, "height": 6, "parent": b, "name": "home"})));
    let add = |s: &mut Session, id: NodeId, trigger: &str, action: Value| {
        ex(s, "proto.interaction.add", json!({"id": id, "trigger": {"type": trigger}, "action": action}));
    };
    add(&mut s, hover, "onHover", json!({"type": "navigate", "dest": b}));
    add(&mut s, hover, "mouseLeave", json!({"type": "navigate", "dest": c}));
    add(&mut s, enter, "mouseEnter", json!({"type": "navigate", "dest": b}));
    add(&mut s, tap, "onHover", json!({"type": "navigate", "dest": c}));
    add(&mut s, tap, "onClick", json!({"type": "navigate", "dest": b}));
    add(&mut s, cover, "mouseLeave", json!({"type": "navigate", "dest": c}));
    add(&mut s, bounce, "mouseEnter", json!({"type": "navigate", "dest": b}));
    add(&mut s, bounce, "mouseLeave", json!({"type": "back"}));
    add(&mut s, web, "mouseEnter", json!({"type": "openUrl", "url": "https://example.com/?a=1&b=2", "newTab": false}));
    add(&mut s, leave, "mouseLeave", json!({"type": "back"}));
    add(&mut s, back, "mouseEnter", json!({"type": "back"}));
    add(&mut s, noback, "mouseLeave", json!({"type": "back"}));
    add(&mut s, home, "mouseEnter", json!({"type": "navigate", "dest": a}));
    // Back on the hover screen, within where `hover` is: clicked, and on mouse enter.
    let clickback = idv(&ex(&mut s, "shape.rectangle", json!({"x": 12, "y": 12, "width": 6, "height": 6, "parent": b})));
    let enterback = idv(&ex(&mut s, "shape.rectangle", json!({"x": 14, "y": 2, "width": 4, "height": 4, "parent": b})));
    add(&mut s, clickback, "onClick", json!({"type": "back"}));
    add(&mut s, enterback, "mouseEnter", json!({"type": "back"}));

    let html = html_of(&ex(&mut s, "file.exportPrototypeHtml", json!({})));
    let script = &html[html.find("<script>").unwrap() + 8..html.find("</script>").unwrap()];
    let page = html.replace(script, "");
    let source =
        format!("const PAGE = {};\nconst SCRIPT = {};\n{STUB}", serde_json::to_string(&page).unwrap(), serde_json::to_string(script).unwrap());
    let path = std::env::temp_dir().join(format!("figcraft-proto-html-{}.js", std::process::id()));
    std::fs::write(&path, source).unwrap();
    let run = std::process::Command::new("node").arg(&path).output();
    let _ = std::fs::remove_file(&path);
    match run {
        // Without Node.js there is nothing to run the script; the markup tests above still hold.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => eprintln!("node not found: the page script was not run"),
        Err(e) => panic!("{e}"),
        Ok(out) => assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)),
    }
}

#[test]
fn hover_triggers_report_what_they_cannot_play() {
    let mut s = Session::new();
    let a = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 200})));
    let b = idv(&ex(&mut s, "frame.create", json!({"x": 200, "y": 0, "width": 100, "height": 200})));
    let back = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 10, "width": 20, "height": 20, "parent": a})));
    let late = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 50, "width": 20, "height": 20, "parent": a})));
    let tab = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 90, "width": 20, "height": 20, "parent": a})));
    ex(&mut s, "proto.interaction.add", json!({"id": back, "trigger": {"type": "onHover"}, "action": {"type": "back"}}));
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": late, "trigger": {"type": "mouseLeave"}, "delayMs": 300, "actions": [{"type": "navigate", "dest": b}, {"type": "back"}]}),
    );
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": tab, "trigger": {"type": "mouseEnter"}, "action": {"type": "openUrl", "url": "https://example.com", "newTab": true}}),
    );

    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    let home = screen(&html_of(&r), 0).to_string();
    assert!(!home.contains("data-hover"), "while hovering only shows frames");
    assert!(
        home.contains("data-leave-run=") && home.contains("data-leave-w=\"300\""),
        "a delayed mouse leave runs both its actions after its delay: {home}"
    );
    assert!(home.contains("data-enter=\"https://example.com\" data-enter-blank"), "a new tab stays a new tab");
    let warnings = r["warnings"].to_string();
    for w in ["while hovering (it shows a frame)", "pop-ups"] {
        assert!(warnings.contains(w), "{w}: {warnings}");
    }
    for w in ["delays", "after its first"] {
        assert!(!warnings.contains(w), "{w}: {warnings}");
    }
}

#[test]
fn a_page_without_frames_is_refused() {
    let mut s = Session::new();
    ex(&mut s, "file.new", json!({}));
    assert!(s.execute("file.exportPrototypeHtml", &json!({})).is_err());
    let r = idv(&ex(&mut s, "shape.rectangle", json!({"x": 0, "y": 0, "width": 10, "height": 10})));
    assert!(s.execute("file.exportPrototypeHtml", &json!({"page": r})).is_err(), "not a page");
}

#[test]
fn zero_size_frames_are_not_screens() {
    let mut s = Session::new();
    let a = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 200})));
    let empty = idv(&ex(&mut s, "frame.create", json!({"x": 200, "y": 0, "width": 0, "height": 200})));
    ex(&mut s, "proto.interaction.add", json!({"id": a, "dest": empty}));
    // Only the flow at the screen that isn't there, so the export has to fall back.
    ex(&mut s, "proto.flow.remove", json!({"start": a}));
    ex(&mut s, "proto.flow.add", json!({"start": empty}));
    assert_eq!(flow_starts(&s), [empty]);

    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    assert_eq!(r["frames"], 1);
    let html = html_of(&r);
    assert!(screen(&html, 0).contains("class=\"s start\""), "a screen with an image shows first");
    assert!(!html.contains("href=\"#s1\""), "no link to a screen that isn't there");
    assert!(r["warnings"].to_string().contains("hidden frames"), "the dropped link is reported");

    ex(&mut s, "edit.delete", json!({"ids": [a]}));
    assert!(s.execute("file.exportPrototypeHtml", &json!({})).is_err(), "only zero-size frames: nothing to show");
}

#[test]
fn hidden_sections_hide_their_frames_and_unplayed_link_details_are_reported() {
    let mut s = Session::new();
    let a = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 100})));
    let b = idv(&ex(&mut s, "frame.create", json!({"x": 1000, "y": 0, "width": 100, "height": 100})));
    let c = idv(&ex(&mut s, "frame.create", json!({"x": 2000, "y": 0, "width": 100, "height": 100})));
    let shown = idv(&ex(&mut s, "node.create", json!({"type": "section", "x": 900, "y": -100, "width": 400, "height": 400})));
    let hidden = idv(&ex(&mut s, "node.create", json!({"type": "section", "x": 1900, "y": -100, "width": 400, "height": 400})));
    ex(&mut s, "node.reparent", json!({"ids": [b], "parent": shown}));
    ex(&mut s, "node.reparent", json!({"ids": [c], "parent": hidden}));
    ex(&mut s, "node.set", json!({"ids": [hidden], "visible": false}));
    let go = idv(&ex(&mut s, "shape.rectangle", json!({"x": 0, "y": 0, "width": 20, "height": 20, "parent": a})));
    let later = idv(&ex(&mut s, "shape.rectangle", json!({"x": 50, "y": 50, "width": 20, "height": 20, "parent": a})));
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": go, "actions": [{"type": "navigate", "dest": shown}, {"type": "openUrl", "url": "https://example.com"}]}),
    );
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": later, "trigger": {"type": "mouseDown"}, "delayMs": 500, "action": {"type": "navigate", "dest": b}}),
    );
    // Only the flow in the hidden section, so the export has to fall back.
    ex(&mut s, "proto.flow.remove", json!({"start": a}));
    ex(&mut s, "proto.flow.add", json!({"start": c}));
    assert_eq!(flow_starts(&s), [c]);

    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    assert_eq!(r["frames"], 2, "the frame in the hidden section is not a screen");
    let html = html_of(&r);
    assert!(screen(&html, 0).contains("class=\"s start\""), "a flow starting in a hidden section falls back to the first screen");
    assert!(html.contains("{\"g\":\"0\",\"go\":\"#s1\"}") || html.contains("\"go\":\"#s1\""), "the section link opens its frame");
    assert!(screen(&html, 0).contains("data-down-w=\"500\""), "a mouse down waits its delay");
    let warnings = r["warnings"].to_string();
    for w in ["after its first", "delays"] {
        assert!(!warnings.contains(w), "{w}: {warnings}");
    }
    assert!(!warnings.contains("section"), "section links are played: {warnings}");
}

#[test]
fn section_links_reopen_the_screen_shown_last_in_the_section() {
    let mut s = Session::new();
    let home = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 100, "name": "Home"})));
    let one = idv(&ex(&mut s, "frame.create", json!({"x": 1000, "y": 0, "width": 100, "height": 100, "name": "One"})));
    let two = idv(&ex(&mut s, "frame.create", json!({"x": 1200, "y": 0, "width": 100, "height": 100, "name": "Two"})));
    let section = idv(&ex(&mut s, "node.create", json!({"type": "section", "x": 900, "y": -100, "width": 500, "height": 400})));
    ex(&mut s, "node.reparent", json!({"ids": [one, two], "parent": section}));
    let link = |s: &mut Session, parent, name: &str, dest| {
        let id = idv(&ex(s, "shape.rectangle", json!({"x": 0, "y": 0, "width": 20, "height": 20, "parent": parent, "name": name})));
        ex(s, "proto.interaction.add", json!({"id": id, "action": {"type": "navigate", "dest": dest}}));
    };
    link(&mut s, home, "To section", section);
    link(&mut s, home, "To one", one);
    link(&mut s, one, "Next", two);
    link(&mut s, two, "Home", home);
    ex(&mut s, "proto.flow.add", json!({"start": home}));

    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    assert_eq!(r["frames"], 3);
    assert!(!r["warnings"].to_string().contains("section"), "{}", r["warnings"]);
    let html = html_of(&r);

    let id = |name: &str| format!("s{}", (0..3).find(|i| screen(&html, *i).contains(&format!("aria-label=\"{name}\""))).unwrap());
    let (h, o, t) = (id("Home"), id("One"), id("Two"));

    // Played: the section opens its first frame, then the one shown last in it; a link to one of
    // the section's frames still opens that frame.
    let scenario = format!(
        "tap('{h}', 'To section'); step(10, 'first'); tap('{o}', 'Next'); step(20, 'second'); tap('{t}', 'Home'); step(30, 'home'); \
         tap('{h}', 'To section'); step(40, 'again'); tap('{t}', 'Home'); step(50, 'homeAgain'); tap('{h}', 'To one'); step(60, 'toOne');"
    );
    let Some(r) = play(&html, &scenario) else { return };
    for (step, shown) in [("first", &o), ("second", &t), ("home", &h), ("again", &t), ("homeAgain", &h), ("toOne", &o)] {
        assert_eq!(r[step]["hash"], format!("#{shown}"), "{step}: {r}");
    }
}

#[test]
fn hovering_over_a_section_link_shows_the_screen_shown_last_in_it() {
    let mut s = Session::new();
    let home = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 100, "name": "Home"})));
    let one = idv(&ex(&mut s, "frame.create", json!({"x": 1000, "y": 0, "width": 100, "height": 100, "name": "One"})));
    let two = idv(&ex(&mut s, "frame.create", json!({"x": 1200, "y": 0, "width": 100, "height": 100, "name": "Two"})));
    let section = idv(&ex(&mut s, "node.create", json!({"type": "section", "x": 900, "y": -100, "width": 500, "height": 400})));
    ex(&mut s, "node.reparent", json!({"ids": [one, two], "parent": section}));
    let link = |s: &mut Session, parent, (x, y): (i64, i64), name: &str, trigger: &str, dest| {
        let id = idv(&ex(s, "shape.rectangle", json!({"x": x, "y": y, "width": 20, "height": 20, "parent": parent, "name": name})));
        ex(s, "proto.interaction.add", json!({"id": id, "trigger": {"type": trigger}, "action": {"type": "navigate", "dest": dest}}));
    };
    link(&mut s, home, (0, 0), "To section", "onClick", section);
    link(&mut s, home, (50, 0), "Peek two", "onHover", two);
    link(&mut s, home, (50, 50), "Peek section", "onHover", section);
    link(&mut s, two, (0, 0), "Home", "onClick", home);
    ex(&mut s, "proto.flow.add", json!({"start": home}));

    let html = html_of(&ex(&mut s, "file.exportPrototypeHtml", json!({})));
    let id = |name: &str| format!("s{}", (0..3).find(|i| screen(&html, *i).contains(&format!("aria-label=\"{name}\""))).unwrap());
    let (h, t) = (id("Home"), id("Two"));
    assert!(screen(&html, h[1..].parse().unwrap()).contains("data-hover-g=\"0\""), "the hover link names its section");

    // A screen a hover shows counts as shown in its section, as in the player; a hover to the
    // section then shows the screen shown last in it, not its first.
    let scenario = format!(
        "point('{h}', 'Peek two'); step(10, 'peek'); point(); step(20, 'left'); tap('{h}', 'To section'); step(30, 'section'); \
         tap('{t}', 'Home'); step(40, 'home'); point('{h}', 'Peek section'); step(50, 'hover');"
    );
    let Some(r) = play(&html, &scenario) else { return };
    assert_eq!(r["peek"]["hover"], t, "{r}");
    assert_eq!(r["left"]["hover"], Value::Null, "{r}");
    assert_eq!(r["section"]["hash"], format!("#{t}"), "the hover screen is the section's last shown: {r}");
    assert_eq!(r["home"]["hash"], format!("#{h}"), "{r}");
    assert_eq!(r["hover"]["hover"], t, "hovering the section link shows its last shown screen: {r}");
}

/// A 100 by 100 frame whose content reaches 300 down, with a link at the bottom and a fixed header.
fn tall_content(s: &mut Session) -> figcraft_doc::NodeId {
    let a = idv(&ex(s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 100, "name": "Feed"})));
    let b = idv(&ex(s, "frame.create", json!({"x": 200, "y": 0, "width": 100, "height": 100})));
    ex(s, "shape.rectangle", json!({"x": 0, "y": 0, "width": 100, "height": 300, "parent": a}));
    let go = idv(&ex(s, "shape.rectangle", json!({"x": 10, "y": 250, "width": 20, "height": 30, "parent": a})));
    ex(s, "proto.interaction.add", json!({"id": go, "dest": b, "transition": {"type": "push", "direction": "left"}}));
    let header = idv(&ex(s, "shape.rectangle", json!({"x": 0, "y": 0, "width": 100, "height": 10, "parent": a})));
    ex(s, "node.set", json!({"ids": [header], "props": {"scrollPosition": "fixed"}}));
    a
}

#[test]
fn a_vertically_scrolling_frame_scrolls_in_a_box_with_its_links() {
    let mut s = Session::new();
    let a = tall_content(&mut s);
    ex(&mut s, "node.set", json!({"ids": [a], "props": {"overflow": "vertical"}}));
    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    let html = html_of(&r);
    let feed = screen(&html, 0);
    assert!(
        feed.contains("style=\"width:min(100.00px,100vw,calc(100vh*100.00/100.00));aspect-ratio:100.00/100.00\""),
        "the screen keeps the frame's size: {feed}"
    );
    assert!(
        feed.contains("<div class=\"v m\" tabindex=\"0\" role=\"region\" aria-label=\"Feed\" style=\"overflow:hidden auto\">"),
        "a scroll container, vertical only, that keyboards can focus: {feed}"
    );
    assert!(feed.contains("<div class=\"c\" style=\"width:100%;aspect-ratio:100.00/300.00\"><img"), "the content is as tall as what scrolls: {feed}");
    // The link sits in the content, at its place in it, so it scrolls with the image.
    let link = &feed[feed.find("<a href=\"#s1\"").unwrap()..];
    assert!(link.contains("left:10.000%;top:83.333%;width:20.000%;height:10.000%"), "{link}");
    assert!(feed.find("<a ").unwrap() > feed.find("class=\"c\"").unwrap() && feed.ends_with("</div></div></div>"), "{feed}");
    // The fixed header is drawn on its own over the content, which is drawn without it.
    // It sticks (the browser keeps it in place) in a box reaching a screen past it, room to stay
    // put however far the screen scrolls; its own size is the header's.
    let pin = &feed[feed.find("<div class=\"pw\"").expect("the fixed header on its own")..];
    assert!(
        pin.starts_with("<div class=\"pw\" style=\"left:0.000%;top:0.000%;width:200.000%;height:103.333%\"><div class=\"p\" data-pin=\"fixed\" style=\"width:50.000%;height:3.226%\"><img"),
        "{pin}"
    );
    assert!(style(&html).contains(".p{position:sticky"), "{}", style(&html));
    assert!(feed.find("<a href=\"#s1\"").unwrap() < feed.find("<div class=\"p\"").unwrap(), "it lies over the content: {feed}");
    assert!(html.contains("p.dataset.pin"), "the page's script keeps it in place");
    // Transitions move the scroll container, keeping its scroll position.
    let push = class_of(feed, "t").unwrap();
    assert!(style(&html).contains(&format!("{push} .out .m{{transform:translate(-100%,0%)}}")), "{}", style(&html));
    assert!(style(&html).contains(".v{width:100%;height:100%}") && style(&html).contains(".v:focus-visible{outline:"), "{}", style(&html));
    // (Only frames that scroll inside a screen, `.sb`, hide theirs, as the player draws none.)
    assert!(
        !style(&html).contains(".v{scrollbar") && !style(&html).contains(".v::-webkit-scrollbar"),
        "the browser's scrollbars stay: {}",
        style(&html)
    );
    assert!(screen(&html, 1).contains("<img loading=\"lazy\" alt=\"Frame") && screen(&html, 1).contains("\" class=\"m\">"), "{}", screen(&html, 1));
    let warnings = r["warnings"].to_string();
    assert!(!warnings.contains("fixed and sticky") && !warnings.contains("scrolling"), "{warnings}");
}

#[test]
fn the_fill_layout_shows_all_of_a_screen_at_the_windows_width_and_the_window_scrolls() {
    let mut s = Session::new();
    let a = tall_content(&mut s);
    ex(&mut s, "node.set", json!({"ids": [a], "props": {"overflow": "vertical"}}));
    let page = s.page().unwrap();
    let mut cache = crate::ScreenCache::default();
    let fill = crate::prototype_page_as(s.doc().unwrap(), page, crate::ProtoLayout::Fill, &mut crate::Inline, &mut cache).unwrap().html;
    let feed = screen(&fill, 0);
    assert!(fill.contains("<body class=\"fill\">"), "the window scrolls");
    assert!(feed.contains("style=\"width:100%;aspect-ratio:100.00/300.00\""), "all of the content, as wide as the window: {feed}");
    assert!(!feed.contains("class=\"v"), "no box of its own: {feed}");
    assert!(feed.contains("data-pin=\"fixed\""), "{feed}");
    let fit = crate::prototype_page(s.doc().unwrap(), page, &mut crate::Inline, &mut cache).unwrap().html;
    assert!(screen(&fit, 0).contains("class=\"v m\""), "fit keeps its box");
}

#[test]
fn a_sticky_layer_and_its_links_move_together() {
    let mut s = Session::new();
    let a = tall_content(&mut s);
    ex(&mut s, "node.set", json!({"ids": [a], "props": {"overflow": "vertical"}}));
    let bar = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 50, "width": 100, "height": 20, "parent": a, "name": "Tabs"})));
    let tab = idv(&ex(&mut s, "shape.rectangle", json!({"x": 50, "y": 0, "width": 50, "height": 20, "parent": bar, "name": "Tab"})));
    let b = s.doc().unwrap().top_frames(s.page().unwrap())[1];
    ex(&mut s, "proto.interaction.add", json!({"id": tab, "dest": b.0}));
    ex(&mut s, "node.set", json!({"ids": [bar], "props": {"scrollPosition": "sticky"}}));
    let html = html_of(&ex(&mut s, "file.exportPrototypeHtml", json!({})));
    let feed = screen(&html, 0);
    let pin = &feed[feed.find("data-pin=\"sticky\"").expect("the sticky bar on its own")..];
    let link = &pin[pin.find("<a href=\"#s1\"").expect("its link inside it")..];
    assert!(link.contains("left:50.000%;top:0.000%;width:50.000%;height:100.000%"), "placed in the bar: {link}");
}

#[test]
fn a_frame_that_scrolls_inside_a_screen_scrolls_in_a_box_with_its_links_and_text() {
    let mut s = Session::new();
    let a = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 100, "name": "Home"})));
    let b = idv(&ex(&mut s, "frame.create", json!({"x": 200, "y": 0, "width": 100, "height": 100})));
    let list = idv(&ex(&mut s, "frame.create", json!({"x": 10, "y": 20, "width": 80, "height": 50, "parent": a, "name": "List"})));
    ex(&mut s, "shape.rectangle", json!({"x": 0, "y": 0, "width": 80, "height": 200, "parent": list}));
    let row = idv(&ex(&mut s, "shape.rectangle", json!({"x": 0, "y": 150, "width": 80, "height": 20, "parent": list, "name": "Row"})));
    ex(&mut s, "proto.interaction.add", json!({"id": row, "dest": b}));
    ex(&mut s, "text.create", json!({"x": 4, "y": 100, "text": "Deep in the list", "parent": list}));
    ex(&mut s, "node.set", json!({"ids": [list], "props": {"overflow": "vertical"}}));
    let jump = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 80, "width": 20, "height": 10, "parent": a})));
    ex(&mut s, "proto.interaction.add", json!({"id": jump, "action": {"type": "scrollTo", "dest": row}}));
    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    let html = html_of(&r);
    let home = screen(&html, 0);
    let bx = &home[home.find("<div class=\"sb\"").expect("the list scrolls in a box of its own")..];
    assert!(
        bx.starts_with("<div class=\"sb\" id=\"b1\" tabindex=\"0\" role=\"region\" aria-label=\"List\" style=\"left:10.000%;top:20.000%;width:80.000%;height:50.000%;overflow:hidden auto\"><div class=\"sc\" style=\"width:100.000%;aspect-ratio:80.00/200.00\"><img"),
        "the box is the frame's size, its content all of what scrolls: {bx}"
    );
    // The row's link and the text sit in the content, so they scroll with it.
    let content = &bx[..bx.find("</div></div>").unwrap()];
    assert!(content.contains("<a href=\"#s1\" aria-label=\"Row\" style=\"left:0.000%;top:75.000%;width:100.000%;height:10.000%\">"), "{content}");
    assert!(content.contains(">Deep in the list</span>"), "{content}");
    assert_eq!(home.matches("Deep in the list").count(), 1, "the text is in the box only: {home}");
    // Scroll to: the box to the row, and the screen to the box.
    assert!(home.contains("data-go=\"sc:0.10000:0.20000:0:b1:0.00000:0.75000\""), "{home}");
    assert!(html.contains("a.closest('.sb')"), "the page's script hits links only where the box shows them");
    let warnings = r["warnings"].to_string();
    assert!(!warnings.contains("scrolling inside screens") && !warnings.contains("scroll to"), "{warnings}");
}

#[test]
fn only_the_start_screens_pictures_load_with_the_page() {
    let mut s = Session::new();
    tall_content(&mut s);
    let html = html_of(&ex(&mut s, "file.exportPrototypeHtml", json!({})));
    let (start, other) = (screen(&html, 0), screen(&html, 1));
    assert!(start.contains("<img ") && !start.contains("loading=\"lazy\""), "{start}");
    assert!(other.contains("<img loading=\"lazy\""), "{other}");
    assert!(html.contains("i.loading='eager'"), "the page fetches the screens the one shown links to");
}

#[test]
fn scroll_to_scrolls_the_screen_to_the_layer_leaving_its_offset() {
    let mut s = Session::new();
    let a = tall_content(&mut s);
    ex(&mut s, "node.set", json!({"ids": [a], "props": {"overflow": "vertical"}}));
    let rooms = idv(&ex(&mut s, "shape.rectangle", json!({"x": 0, "y": 200, "width": 100, "height": 40, "parent": a, "name": "Rooms"})));
    let button = idv(&ex(&mut s, "shape.rectangle", json!({"x": 60, "y": 20, "width": 30, "height": 10, "parent": a})));
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": button, "action": {"type": "scrollTo", "dest": rooms, "offset": [0, 10]}, "transition": {"type": "dissolve"}, "durationMs": 400}),
    );
    // A second click interaction: the player runs only the first.
    ex(&mut s, "proto.interaction.add", json!({"id": button, "dest": rooms}));
    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    let html = html_of(&r);
    let feed = screen(&html, 0);
    // The layer is 200 down 300 of content; 10 is left above it.
    assert!(feed.contains("data-go=\"sc:0.00000:0.63333:400\""), "{feed}");
    assert!(html.contains("t.startsWith('sc:')"), "the page's script scrolls");
    let warnings = r["warnings"].to_string();
    assert!(!warnings.contains("scroll to") && !warnings.contains("after its first"), "{warnings}");
}

#[test]
fn a_frame_set_to_no_scrolling_exports_without_a_scroll_container() {
    let mut s = Session::new();
    tall_content(&mut s);
    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    let html = html_of(&r);
    let feed = screen(&html, 0);
    assert!(!html.contains("class=\"v") && !html.contains("class=\"c\""), "{feed}");
    assert!(feed.contains("aspect-ratio:100.00/100.00\"><img alt=\"Feed\"") && feed.contains("\" class=\"m\">"), "{feed}");
    assert!(!feed.contains("<a href"), "the link past the frame's edge is clipped away: {feed}");
    assert!(!r["warnings"].to_string().contains("fixed and sticky"), "{}", r["warnings"]);
}

#[test]
fn a_horizontally_scrolling_frame_fits_its_height_to_the_box() {
    let mut s = Session::new();
    let a = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 100, "name": "Row"})));
    let b = idv(&ex(&mut s, "frame.create", json!({"x": 400, "y": 0, "width": 100, "height": 100})));
    ex(&mut s, "shape.rectangle", json!({"x": 0, "y": 0, "width": 300, "height": 100, "parent": a}));
    let go = idv(&ex(&mut s, "shape.rectangle", json!({"x": 250, "y": 80, "width": 30, "height": 20, "parent": a})));
    ex(&mut s, "proto.interaction.add", json!({"id": go, "dest": b}));
    ex(&mut s, "node.set", json!({"ids": [a], "props": {"overflow": "horizontal"}}));
    let html = html_of(&ex(&mut s, "file.exportPrototypeHtml", json!({})));
    let row = screen(&html, 0);
    assert!(row.contains("aspect-ratio:100.00/100.00\"><div class=\"v m\""), "{row}");
    assert!(row.contains("style=\"overflow:auto hidden\">"), "sideways only: {row}");
    // Sized by the box's height, a horizontal scrollbar shrinks the content instead of hiding
    // its bottom (and the link there) on the axis that can't scroll.
    assert!(row.contains("<div class=\"c\" style=\"height:100%;aspect-ratio:300.00/100.00\"><img"), "{row}");
    assert!(row.contains("left:83.333%;top:80.000%;width:10.000%;height:20.000%"), "{row}");
}

#[test]
fn links_of_a_frame_that_does_not_clip_stay_inside_its_image() {
    let mut s = Session::new();
    let a = tall_content(&mut s);
    ex(&mut s, "node.set", json!({"ids": [a], "props": {"overflow": "vertical", "clip": false}}));
    let b = idv(&ex(&mut s, "frame.create", json!({"x": 400, "y": 0, "width": 100, "height": 100})));
    // One link hangs past the right edge (the frame scrolls only vertically), one lies wholly past it.
    let half = idv(&ex(&mut s, "shape.rectangle", json!({"x": 80, "y": 30, "width": 100, "height": 30, "parent": a})));
    let out = idv(&ex(&mut s, "shape.rectangle", json!({"x": 150, "y": 60, "width": 40, "height": 30, "parent": a})));
    for id in [half, out] {
        ex(&mut s, "proto.interaction.add", json!({"id": id, "dest": b}));
    }
    let html = html_of(&ex(&mut s, "file.exportPrototypeHtml", json!({})));
    let feed = screen(&html, 0);
    assert!(feed.contains("<div class=\"c\" style=\"width:100%;aspect-ratio:100.00/300.00\">"), "{feed}");
    assert!(feed.contains("left:80.000%;top:10.000%;width:20.000%;height:10.000%"), "cut to the image: {feed}");
    assert_eq!(feed.matches("<a href=\"#s2\"").count(), 1, "the link past the image is dropped: {feed}");
    // Links only: a pinned layer's box (`pw`) reaches past the screen on purpose.
    for (at, _) in feed.match_indices("style=\"left:").filter(|(at, _)| !feed[..*at].ends_with("class=\"pw\" ")) {
        let at = at + "style=\"".len();
        let rest = &feed[at..at + feed[at..].find('"').unwrap()];
        let n = |key: &str| -> f64 {
            let i = rest.find(key).unwrap() + key.len();
            rest[i..i + rest[i..].find('%').unwrap()].parse().unwrap()
        };
        assert!(n("left:") >= 0.0 && n("left:") + n("width:") <= 100.0 + 1e-9, "{rest}");
        assert!(n("top:") >= 0.0 && n("top:") + n("height:") <= 100.0 + 1e-9, "{rest}");
    }
}

#[test]
fn a_frame_bigger_than_the_device_scrolls_through_its_whole_size() {
    let mut s = Session::new();
    let a = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 393, "height": 1704})));
    let inner = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 100, "parent": a})));
    ex(&mut s, "proto.settings", json!({"device": "iPhone 16"}));
    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    let feed = screen(&html_of(&r), 0).to_string();
    assert!(feed.contains("aspect-ratio:393.00/852.00\"><div class=\"v m\" tabindex=\"0\""), "the device's screen shows: {feed}");
    assert!(feed.contains("style=\"overflow:hidden auto\">"), "{feed}");
    assert!(feed.contains("<div class=\"c\" style=\"width:100%;aspect-ratio:393.00/1704.00\">"), "{feed}");
    assert!(!r["warnings"].to_string().contains("scrolling"), "{}", r["warnings"]);

    // A frame that fits the screen doesn't scroll, nor does one inside it with nothing past its edges.
    ex(&mut s, "node.set", json!({"ids": [a], "props": {"height": 800}}));
    ex(&mut s, "node.set", json!({"ids": [inner], "props": {"overflow": "both"}}));
    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    assert!(!html_of(&r).contains("class=\"v") && !html_of(&r).contains("class=\"sb"), "{}", html_of(&r));
    assert!(!r["warnings"].to_string().contains("scrolling"), "{}", r["warnings"]);
}

#[test]
fn after_delays_follow_their_link_once_the_screen_has_shown() {
    let mut s = Session::new();
    let a = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 200, "name": "Splash"})));
    let b = idv(&ex(&mut s, "frame.create", json!({"x": 200, "y": 0, "width": 100, "height": 200, "name": "Home"})));
    let inner = idv(&ex(&mut s, "shape.rectangle", json!({"x": 210, "y": 10, "width": 20, "height": 20, "parent": b})));
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": a, "trigger": {"type": "afterDelay", "ms": 1500}, "action": {"type": "navigate", "dest": b}, "transition": {"type": "dissolve"}}),
    );
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": inner, "trigger": {"type": "afterDelay", "ms": 3000}, "actions": [{"type": "back"}, {"type": "openUrl", "url": "https://example.com"}]}),
    );
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": b, "trigger": {"type": "afterDelay", "ms": 9000}, "action": {"type": "openUrl", "url": "https://example.com/x"}}),
    );

    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    let html = html_of(&r);
    let (splash, home) = (screen(&html, 0), screen(&html, 1));
    assert!(splash.contains("<a hidden data-after=\"1500\" href=\"#s1\" data-t="), "the delay's link plays its transition: {splash}");
    assert!(!r["warnings"].to_string().contains("transitions after a delay"), "{}", r["warnings"]);
    assert!(
        home.contains("<a hidden data-after=\"3000\" href=\"#\" role=\"button\" data-run=\""),
        "a layer's delay counts too, both its actions in order"
    );
    assert!(home.contains("data-after=\"9000\" href=\"https://example.com/x\" target=\"_blank\""), "open link in a new tab");
    assert_eq!(splash.matches("<a ").count(), 1, "a delay alone makes no click area");
    assert!(!html.contains("http://") && !html.contains("@font-face") && !html.contains(" src=\"http"), "no network or fonts");
    let warnings = r["warnings"].to_string();
    assert!(!warnings.contains("After delay"), "{warnings}");
    assert!(!warnings.contains("after its first"), "{warnings}");
}

/// Plays an exported page's script against a small stand-in for a browser on a clock of its own:
/// timers past the browser's limit fire at once, hash changes arrive as tasks after the timers
/// already due, and a new tab opened without a click is blocked. A test's scenario follows it:
/// `step(ms, name)` runs the clock to `ms` and notes what shows as `name`, `tap(screen, layer)`
/// clicks a layer's link (as a keyboard does), `press` and `release` put the mouse button down and
/// up on one (`release()` outside any), `mclick` clicks it with the mouse, `point(screen, layer)` moves the mouse onto it (`point()` out of the
/// window) and `hover` notes the hover screen shown, `away(ms)` leaves the page until `ms` and comes back to it. `played`
/// lists the transition classes that played (only with `MOTION`).
const PAGE_HARNESS: &str = r##"
const fs = require('fs');
const html = fs.readFileSync(process.argv[process.argv.length - 1], 'utf8');
let now = 0, seq = 0, timers = [];
const setTimeout = (f, d) => { d = +d; if (!(d <= 2147483647)) d = 1; const id = ++seq; timers.push({ id, at: now + Math.max(d, 0), f }); return id; };
const clearTimeout = id => { timers = timers.filter(x => x.id !== id); };
const advance = to => { for (;;) { timers.sort((a, b) => a.at - b.at || a.id - b.id); const n = timers[0]; if (!n || n.at > to) break; timers.shift(); now = n.at; n.f(); } now = to; };
const hashListeners = [], clicks = [], moves = [], downs = [], ups = [], touchmoves = [], lost = [], visits = [], opened = [], played = [];
let entries = [{ hash: '', state: null }], idx = 0;
const hashchange = () => setTimeout(() => hashListeners.forEach(f => f()), 0);
const location = {
  get hash() { return entries[idx].hash; },
  set hash(v) { if (v === entries[idx].hash) return; entries = entries.slice(0, idx + 1); entries.push({ hash: v, state: null }); idx++; visits.push(v); hashchange(); },
};
const history = {
  get state() { return entries[idx].state; },
  replaceState(s) { entries[idx].state = s; },
  back() {
    setTimeout(() => {
      if (idx === 0) return;
      const was = entries[idx--].hash;
      visits.push(entries[idx].hash);
      if (entries[idx].hash !== was) hashListeners.forEach(f => f());
    }, 0);
  },
};
const sections = [];
for (const m of html.matchAll(/<section id="(s\d+)" class="([^"]*)"(?: data-g="([^"]*)")?([^>]*)>([\s\S]*?)<\/section>/g)) {
  const cls = new Set(m[2].split(' '));
  const w = +(m[4].match(/data-w="([\d.]+)"/) || [0, 100])[1];
  const ratio = (m[4].match(/aspect-ratio:([\d.]+)\/([\d.]+)/) || [0, 1, 1]).slice(1).map(Number);
  const s = {
    id: m[1], classList: { contains: c => cls.has(c), add: c => cls.add(c), remove: c => cls.delete(c) }, anchors: [], dataset: { g: m[3], w },
    // Each screen fills a 100 by 100 window.
    getBoundingClientRect: () => ({ top: 0, right: 100, bottom: 100, left: 0, width: 100, height: 100 }), style: { setProperty() {}, removeProperty() {}, cssText: '' },
    querySelector: sel => (sel === '.v' ? null : {}),
    // An overlay's size follows the width the script gives it.
    get offsetWidth() { return parseFloat(s.style.width) || 0; },
    get offsetHeight() { return (s.offsetWidth * ratio[1]) / ratio[0]; },
    before() {}, contains: t => t === s || s.anchors.includes(t),
  };
  for (const am of m[5].matchAll(/<a ([^>]*)>([^<]*)<\/a>/g)) {
    const at = {};
    for (const x of am[1].matchAll(/([\w-]+)(?:="([^"]*)")?/g)) at[x[1]] = x[2] ?? '';
    const href = at.href || '';
    const pc = n => +((at.style || '').match(new RegExp(n + ':([\\d.]+)%')) || [0, 0])[1];
    const dataset = {};
    for (const k in at) if (k.startsWith('data-')) dataset[k.slice(5).replace(/-(\w)/g, (_, c) => c.toUpperCase())] = at[k];
    const a = {
      getBoundingClientRect: () => ({ left: pc('left'), top: pc('top'), right: pc('left') + pc('width'), bottom: pc('top') + pc('height') }),
      text: am[2], label: at['aria-label'], href: href.startsWith('#') ? 'file:///p.html' + href : href, hash: href.startsWith('#') ? href : '',
      target: at.target || '', hidden: 'hidden' in at, className: '', dataset,
      matches: sel => sel === '[href^="#s"]' && href.startsWith('#s'), closest: () => a,
      // `trusted`: the viewer's click (`tap`), not one the page's script makes.
      click(trusted) {
        let prevented = false;
        clicks.forEach(l => l({ target: a, isTrusted: !!trusted, preventDefault() { prevented = true; } }));
        if (prevented) return;
        if (href.startsWith('javascript:')) new Function('history', href.slice(11))(history);
        else if (href.startsWith('#')) location.hash = href;
      },
    };
    s.anchors.push(a);
  }
  s.querySelectorAll = sel =>
    sel === 'a[data-after]' ? s.anchors.filter(a => a.dataset.after !== undefined) : sel === 'a:not([data-after])' ? s.anchors.filter(a => a.dataset.after === undefined) : [];
  sections.push(s);
}
const all = () => sections.flatMap(s => s.anchors);
const layers = [];
const document = {
  addEventListener: (k, f) => { if (k === 'click') clicks.push(f); else if (k === 'pointermove') moves.push(f); else if (k === 'pointerdown') downs.push(f); else if (k === 'pointerup') ups.push(f); else if (k === 'touchmove') touchmoves.push(f); },
  // The page holds a pointer (`captured`) until it is released or `lose()` takes it away.
  documentElement: {
    addEventListener: (k, f) => { if (k === 'lostpointercapture') lost.push(f); },
    setPointerCapture: id => { captured = id; },
  },
  getElementById: id => sections.find(s => s.id === id) || null,
  querySelector: sel =>
    sel === '.start' ? sections.find(s => s.classList.contains('start')) : sel === '.s:target' ? sections.find(s => '#' + s.id === location.hash) || null
    : sections.find(s => '#' + s.id === sel) || null,
  // `h` marks a hover screen, no transition.
  body: { classList: { add: c => { if (c !== 'h') played.push(c); }, remove() {} }, offsetWidth: 0, append: e => layers.push(e) },
  // The layers overlays open in.
  createElement: () => {
    const e = { style: {}, className: '', kids: [], clicks: [], addEventListener: (k, f) => { if (k === 'click') e.clicks.push(f); }, append: (...c) => e.kids.push(...c), remove: () => layers.splice(layers.indexOf(e), 1) };
    return e;
  },
  createComment: () => ({ replaceWith() {} }),
  querySelectorAll: sel => (sel === '.late' ? all().filter(a => a.className === 'late') : []),
};
const open = u => { opened.push(u); return null; };
const performance = { now: () => now };
const pageListeners = { pagehide: [], pageshow: [], blur: [] };
const addEventListener = (k, f) => { if (k === 'hashchange') hashListeners.push(f); else if (pageListeners[k]) pageListeners[k].push(f); };
const a = html.indexOf('<script>') + 8;
// Unless the test asks for motion, the viewer asks for reduced motion and no transition plays.
const matchMedia = () => ({ matches: !MOTION });
const getComputedStyle = () => ({ transitionDuration: '0.3s' });
const dispatchEvent = () => {};
new Function('document', 'location', 'history', 'performance', 'setTimeout', 'clearTimeout', 'open', 'addEventListener', 'matchMedia', 'getComputedStyle', 'dispatchEvent', 'innerWidth', 'innerHeight', html.slice(a, html.indexOf('</' + 'script>', a)))(
  document, location, history, performance, setTimeout, clearTimeout, open, addEventListener, matchMedia, getComputedStyle, dispatchEvent, 100, 100);
const out = {};
// The open overlays, bottom first: their screen and where it sits in the base screen.
const overlays = () => layers.map(l => { const el = l.kids[0].kids[1]; return { id: el.id, left: el.style.left, top: el.style.top, width: el.style.width, background: l.kids[0].kids[0].style.background ?? null }; });
// A click on the top overlay's layer, outside the overlay.
const outside = () => {
  const l = layers[layers.length - 1];
  let stopped = false;
  const ev = { target: l, isTrusted: true, preventDefault() {}, stopPropagation() { stopped = true; } };
  l.clicks.forEach(f => f(ev));
  if (!stopped) clicks.forEach(f => f({ target: { closest: () => null }, isTrusted: true, preventDefault() {} }));
};
const snap = k => { out[k] = { overlays: overlays(), hash: location.hash, hover: (sections.find(s => s.classList.contains('hov')) || {}).id ?? null, visits: visits.slice(), played: played.slice(), opened: opened.slice(), shown: all().filter(a => !a.hidden && a.className === 'late').map(a => a.text) }; };
const step = (to, k) => { advance(to); snap(k); };
const tap = (id, label) => { sections.find(s => s.id === id).anchors.find(a => a.label === label).click(true); };
// The mouse button goes down on a layer, and comes up on one (or outside any link without `id`);
// `mclick` is a mouse click: down and up on the layer, then the click with its count.
const anchor = (id, label) => (id ? sections.find(s => s.id === id).anchors.find(a => a.label === label) : { closest: () => null });
const press = (id, label) => downs.forEach(f => f({ button: 0, pointerType: 'mouse', target: anchor(id, label) }));
const release = (id, label) => ups.forEach(f => f({ button: 0, pointerType: 'mouse', target: anchor(id, label) }));
// A press with a pointer (`'mouse'`, `'touch'`, `'pen'`) at the middle of a layer's hotspot,
// `drag(dx, dy)` moves it that far from where it went down (a mouse with its button down, unless
// `buttons` is 0), and `lift()` ends it. `touch(dx, dy)` moves a finger that far and says whether
// the page kept it from scrolling; `blur()` takes the focus from the window.
let pid = 0, at0 = [0, 0], captured = null;
const hold = (id, label, pointerType = 'mouse') => {
  const r = anchor(id, label).getBoundingClientRect();
  at0 = [(r.left + r.right) / 2, (r.top + r.bottom) / 2];
  pid++;
  downs.forEach(f => f({ button: 0, pointerType, pointerId: pid, clientX: at0[0], clientY: at0[1], target: anchor(id, label) }));
};
const drag = (dx, dy, pointerType = 'mouse', buttons = 1) =>
  moves.forEach(f => f({ pointerType, pointerId: pid, buttons, clientX: at0[0] + dx, clientY: at0[1] + dy }));
const touch = (dx, dy) => {
  let kept = false;
  touchmoves.forEach(f => f({ touches: [{ clientX: at0[0] + dx, clientY: at0[1] + dy }], preventDefault() { kept = true; } }));
  return kept;
};
const blur = () => pageListeners.blur.forEach(f => f());
const lose = () => { const id = captured; captured = null; lost.forEach(f => f({ pointerId: id })); };
const lift = (pointerType = 'mouse') => ups.forEach(f => f({ button: 0, pointerType, pointerId: pid, target: { closest: () => null } }));
const mclick = (id, label) => { press(id, label); release(id, label); const a = anchor(id, label); clicks.forEach(l => l({ target: a, detail: 1, preventDefault() {} })); };
// The mouse moves to the middle of a layer's hotspot, or out of the window without `id`.
const point = (id, label) => {
  const r = id ? sections.find(s => s.id === id).anchors.find(a => a.label === label).getBoundingClientRect() : { left: -10, right: -10, top: -10, bottom: -10 };
  moves.forEach(f => f({ pointerType: 'mouse', clientX: (r.left + r.right) / 2, clientY: (r.top + r.bottom) / 2 }));
};
// The tab leaves for another page until `to`, then the browser brings this one back from its
// cache: the page's timers stand still meanwhile, and those still set run on return.
const away = to => { pageListeners.pagehide.forEach(f => f({ persisted: true })); out.timersWhileAway = timers.length; now = to; pageListeners.pageshow.forEach(f => f({ persisted: true })); };
"##;

/// What the page's script did in `scenario` (see `PAGE_HARNESS`), or `None` without Node.js.
fn play(html: &str, scenario: &str) -> Option<Value> {
    play_with(html, scenario, false)
}

/// `play`, with transitions playing when `motion` is on.
fn play_with(html: &str, scenario: &str, motion: bool) -> Option<Value> {
    use std::io::Write as _;
    use std::process::{Command, Stdio};

    let dir = crate::plugins_tests::TempDir(std::env::temp_dir().join(format!("figcraft-proto-html-{}-{}", std::process::id(), html.len())));
    std::fs::create_dir_all(&dir.0).unwrap();
    let page = dir.0.join("prototype.html");
    std::fs::write(&page, html).unwrap();
    let child = Command::new("node").arg("-").arg(&page).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("skipping the page's script: Node.js is unavailable");
            return None;
        }
        Err(e) => panic!("{e}"),
    };
    let script = format!("const MOTION = {motion};{PAGE_HARNESS}{scenario}\nconsole.log(JSON.stringify(out));\n");
    child.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    Some(serde_json::from_slice(&out.stdout).unwrap())
}

#[test]
fn delay_timers_count_from_when_their_screen_shows_and_stop_when_it_changes() {
    let mut s = Session::new();
    let a = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 100})));
    let b = idv(&ex(&mut s, "frame.create", json!({"x": 200, "y": 0, "width": 100, "height": 100})));
    let c = idv(&ex(&mut s, "frame.create", json!({"x": 400, "y": 0, "width": 100, "height": 100})));
    let home = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 10, "width": 20, "height": 20, "parent": b, "name": "Home"})));
    // Two delays due at once on A: only the first may act.
    for dest in [b, c] {
        ex(
            &mut s,
            "proto.interaction.add",
            json!({"id": a, "trigger": {"type": "afterDelay", "ms": 1000}, "action": {"type": "navigate", "dest": dest}}),
        );
    }
    ex(&mut s, "proto.interaction.add", json!({"id": b, "trigger": {"type": "afterDelay", "ms": 3000}, "action": {"type": "navigate", "dest": c}}));
    ex(&mut s, "proto.interaction.add", json!({"id": home, "action": {"type": "navigate", "dest": a}}));
    // Longer than a browser's timer holds.
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": c, "trigger": {"type": "afterDelay", "ms": 3_000_000_000_u32}, "action": {"type": "openUrl", "url": "https://example.com/next"}}),
    );
    let html = html_of(&ex(&mut s, "file.exportPrototypeHtml", json!({})));
    let scenario = "step(1000, 'first'); advance(1500); tap('s1', 'Home'); step(1500, 'clicked'); step(4500, 'beforeRestart'); \
                    step(5600, 'restarted'); step(5600 + 2.5e9, 'longWait'); step(5600 + 3e9, 'longDone');";
    let Some(r) = play(&html, scenario) else { return };

    assert_eq!(r["first"]["visits"], json!(["#s1"]), "of two delays due at once, only the first acts");
    assert_eq!(r["clicked"]["hash"], "#s0", "a click before B's delay leaves B");
    assert_eq!(r["beforeRestart"]["visits"], json!(["#s1", "#s0", "#s1"]), "B's first timer stopped with the click");
    assert_eq!(r["restarted"]["hash"], "#s2", "back on B, its delay counts again from when it showed");
    assert_eq!(r["longWait"]["opened"], json!([]), "a long delay waits it out");
    assert_eq!(r["longDone"]["opened"], json!(["https://example.com/next"]));
    assert_eq!(r["longDone"]["shown"], json!(["https://example.com/next"]), "a blocked new tab shows its link to click");
}

#[test]
fn going_back_shows_a_screen_whose_delays_count_again() {
    let mut s = Session::new();
    let a = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 100})));
    let b = idv(&ex(&mut s, "frame.create", json!({"x": 200, "y": 0, "width": 100, "height": 100})));
    let again = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 10, "width": 20, "height": 20, "parent": a, "name": "Again"})));
    let back = idv(&ex(&mut s, "shape.rectangle", json!({"x": 50, "y": 10, "width": 20, "height": 20, "parent": a, "name": "Back"})));
    ex(&mut s, "proto.interaction.add", json!({"id": again, "action": {"type": "navigate", "dest": a}}));
    ex(&mut s, "proto.interaction.add", json!({"id": back, "action": {"type": "back"}}));
    ex(&mut s, "proto.interaction.add", json!({"id": a, "trigger": {"type": "afterDelay", "ms": 1000}, "action": {"type": "navigate", "dest": b}}));
    ex(&mut s, "proto.interaction.add", json!({"id": b, "trigger": {"type": "afterDelay", "ms": 500}, "action": {"type": "back"}}));
    let html = html_of(&ex(&mut s, "file.exportPrototypeHtml", json!({})));
    // The start screen opens without a fragment; its link to itself adds an entry with one, and
    // Back returns to the entry without: the same screen.
    let scenario = "advance(200); tap('s0', 'Again'); advance(300); tap('s0', 'Back'); step(1250, 'backOnStart'); step(1300, 'delayAfterBack'); \
                    step(1799, 'beforeDelayedBack'); step(1800, 'delayedBack'); step(2799, 'beforeAgain'); step(2800, 'again');";
    let Some(r) = play(&html, scenario) else { return };

    assert_eq!(r["backOnStart"]["visits"], json!(["#s0", ""]), "{r}");
    assert_eq!(r["backOnStart"]["hash"], "", "A's delay counts from the Back, not from the start");
    assert_eq!(r["delayAfterBack"]["hash"], "#s1", "back on the same screen, its delay still runs");
    assert_eq!(r["beforeDelayedBack"]["hash"], "#s1");
    assert_eq!(r["delayedBack"]["hash"], "", "B's delay goes back");
    assert_eq!(r["beforeAgain"]["hash"], "", "A's delay counts from when the delayed Back showed it");
    assert_eq!(r["again"]["visits"], json!(["#s0", "", "#s1", "", "#s1"]), "{r}");
}

#[test]
fn coming_back_from_a_link_in_the_same_tab_counts_the_delay_again() {
    let mut s = Session::new();
    let a = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 100})));
    ex(&mut s, "frame.create", json!({"x": 200, "y": 0, "width": 100, "height": 100}));
    let b = idv(&ex(&mut s, "frame.create", json!({"x": 400, "y": 0, "width": 100, "height": 100})));
    let leave = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 10, "width": 20, "height": 20, "parent": a, "name": "Leave"})));
    ex(&mut s, "proto.interaction.add", json!({"id": leave, "action": {"type": "openUrl", "url": "https://example.com", "openInNewTab": false}}));
    ex(&mut s, "proto.interaction.add", json!({"id": a, "trigger": {"type": "afterDelay", "ms": 1000}, "action": {"type": "navigate", "dest": b}}));
    let html = html_of(&ex(&mut s, "file.exportPrototypeHtml", json!({})));
    let scenario = "advance(500); tap('s0', 'Leave'); away(5000); step(5000, 'returned'); step(5999, 'beforeDue'); step(6000, 'due');";
    let Some(r) = play(&html, scenario) else { return };

    assert_eq!(r["timersWhileAway"], 0, "leaving the page cancels the delay");
    assert_eq!(r["returned"]["hash"], "", "the delay didn't run out while the viewer was away");
    assert_eq!(r["beforeDue"]["hash"], "", "it counts from the return");
    assert_eq!(r["due"]["hash"], "#s2");
}

/// The `<style>` of the page.
/// The source of a screen's first picture.
fn img_src(screen: &str) -> &str {
    let at = &screen[screen.find(" src=\"").expect("a picture") + 6..];
    &at[..at.find('"').unwrap()]
}

fn style(html: &str) -> &str {
    let at = html.find("<style>").unwrap();
    &html[at..at + html[at..].find("</style>").unwrap()]
}

/// The selector of the `data-{attr}` transition class of the first link in `screen`.
fn class_of(screen: &str, attr: &str) -> Option<String> {
    let at = screen.find(&format!("data-{attr}=\"")).map(|i| i + attr.len() + 7)?;
    Some(format!(".t{}", &screen[at..at + screen[at..].find('"').unwrap()]))
}

#[test]
fn navigate_transitions_play_as_css_and_back_plays_them_reversed() {
    let mut s = Session::new();
    let mut frames = Vec::new();
    for x in [0, 200, 400, 600] {
        frames.push(idv(&ex(&mut s, "frame.create", json!({"x": x, "y": 0, "width": 100, "height": 200}))));
    }
    let hot: Vec<_> =
        frames.iter().map(|f| idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 10, "width": 20, "height": 20, "parent": f})))).collect();
    let push = json!({"type": "push", "direction": "left"});
    ex(&mut s, "proto.interaction.add", json!({"id": hot[0], "dest": frames[1], "transition": push, "durationMs": 450, "easing": "easeIn"}));
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": hot[1], "dest": frames[2], "transition": {"type": "slideOut", "direction": "top"}, "durationMs": 200, "easing": "linear"}),
    );
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": hot[2], "dest": frames[3], "transition": {"type": "smartAnimate"}, "easing": {"customBezier": {"x1": 0.1, "y1": 0.2, "x2": 0.3, "y2": 1.4}}}),
    );
    ex(&mut s, "proto.interaction.add", json!({"id": hot[3], "dest": frames[0]}));

    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    let html = html_of(&r);
    let css = style(&html);

    // Push left: the next screen comes from the right, the current one leaves to the left.
    let (push, push_back) = (class_of(screen(&html, 0), "t").unwrap(), class_of(screen(&html, 0), "r").unwrap());
    assert_ne!(push, push_back);
    let ease_in = "cubic-bezier(0.32,0,0.67,0)";
    for rule in [
        format!("{push}:not(.from) .in .m,{push}:not(.from) .out .m{{transition:transform 0.45s {ease_in},opacity 0.45s {ease_in}}}"),
        format!("{push}.from .in .m{{transform:translate(100%,0%)}}"),
        format!("{push} .out .m{{transform:translate(-100%,0%)}}{push}.from .out .m{{transform:none}}"),
        // Back plays the push the other way, as long and with the same easing.
        format!("{push_back}:not(.from) .in .m,{push_back}:not(.from) .out .m{{transition:transform 0.45s {ease_in}"),
        format!("{push_back}.from .in .m{{transform:translate(-100%,0%)}}"),
        format!("{push_back} .out .m{{transform:translate(100%,0%)}}"),
    ] {
        assert!(css.contains(&rule), "{rule}\n{css}");
    }

    // Slide out up: the current screen leaves upward on top, the next one rises 30% under it.
    let (slide, slide_back) = (class_of(screen(&html, 1), "t").unwrap(), class_of(screen(&html, 1), "r").unwrap());
    for rule in [
        format!("transition:transform 0.2s linear,opacity 0.2s linear}}{slide}.from .in .m{{transform:translate(0%,30%)}}"),
        format!("{slide} .out .m{{transform:translate(0%,-100%)}}"),
        format!("{slide} .out{{z-index:2}}"),
        // Reversed it is a slide in down: the screen shown comes down over the one left.
        format!("{slide_back}.from .in .m{{transform:translate(0%,-100%)}}"),
        format!("{slide_back} .out .m{{transform:translate(0%,30%)}}"),
    ] {
        assert!(css.contains(&rule), "{rule}\n{css}");
    }
    assert!(!css.contains(&format!("{slide_back} .out{{z-index")), "the slide in draws the screen shown on top");

    // Smart animate with no layers that change dissolves, the same both ways.
    let fade = class_of(screen(&html, 2), "t").unwrap();
    assert_eq!(class_of(screen(&html, 2), "r"), Some(fade.clone()), "a dissolve back is the same class");
    assert!(
        css.contains(&format!("{fade}:not(.from) .in .m,{fade}:not(.from) .out .m{{transition:transform 0.3s cubic-bezier(0.1,0.2,0.3,1.4)")),
        "{css}"
    );
    assert!(css.contains(&format!("{fade}.from .in .m{{transform:translate(0%,0%);opacity:0}}")), "{css}");
    assert!(!r["warnings"].to_string().contains("smart animate"), "{}", r["warnings"]);

    // Instant links carry no transition; no transition is reported as left out.
    assert_eq!((class_of(screen(&html, 3), "t"), class_of(screen(&html, 3), "r")), (None, None));
    assert!(!r["warnings"].to_string().contains("transitions"), "{}", r["warnings"]);
    // The script plays the reached entry's transition forward and the left entry's reverse back.
    assert!(
        html.contains("history.replaceState({i:st.i+1,t:m.t,r:m.r},'')")
            && html.contains("go(back?'back':a.hash,0,a.dataset)")
            && html.contains("n.i<st.i?st.r")
    );
    // While a transition plays, neither screen's hotspots can be clicked or focused; the classes
    // that hide them go when it ends or is cut short.
    assert!(css.contains(".s.in a,.s.out a{visibility:hidden;pointer-events:none}"), "{css}");
    assert!(html.contains("if(end)end();") && html.contains("f.classList.remove('out');t.classList.remove('in')"));
}

#[test]
fn screens_of_different_sizes_move_inside_the_screen_shown() {
    let mut s = Session::new();
    let narrow = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 200})));
    let wide = idv(&ex(&mut s, "frame.create", json!({"x": 200, "y": 0, "width": 400, "height": 300})));
    let to_wide = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 10, "width": 20, "height": 20, "parent": narrow})));
    let to_narrow = idv(&ex(&mut s, "shape.rectangle", json!({"x": 210, "y": 10, "width": 20, "height": 20, "parent": wide})));
    ex(&mut s, "proto.interaction.add", json!({"id": to_wide, "dest": wide, "transition": {"type": "push", "direction": "left"}}));
    ex(&mut s, "proto.interaction.add", json!({"id": to_narrow, "dest": narrow, "transition": {"type": "dissolve"}}));
    let html = html_of(&ex(&mut s, "file.exportPrototypeHtml", json!({})));
    let css = style(&html);

    // Forward (narrow to wide) and back (wide to narrow) both clip to the box of the screen shown:
    // it clips its own image, and the screen left is cut to that box, not to its own.
    assert!(css.contains(".s.in{overflow:hidden;overflow:clip;z-index:1}"), "{css}");
    assert!(css.contains("pointer-events:none;clip-path:var(--clip,none)}"), "{css}");
    assert!(!css.contains(".s.out{overflow") && !css.contains(".s.in,.s.out{overflow"), "the screen left is not cut to its own box: {css}");
    assert!(
        html.contains("const a=t.getBoundingClientRect(),o=f.getBoundingClientRect();f.style.setProperty('--clip',`inset(${a.top-o.top}px ${o.right-a.right}px ${o.bottom-a.bottom}px ${a.left-o.left}px)`)"),
        "the clip is the shown screen's box, measured from the screen left (negative where it is bigger)"
    );
    assert!(html.contains("f.style.removeProperty('--clip')"), "the clip goes when the transition ends");
    let (push, push_back) = (class_of(screen(&html, 0), "t").unwrap(), class_of(screen(&html, 0), "r").unwrap());
    assert!(!css.contains(&format!("{push} .s.out{{clip-path:none}}")) && !css.contains(&format!("{push_back} .s.out{{clip-path:none}}")));
    // A dissolve shows both screens whole.
    let fade = class_of(screen(&html, 1), "t").unwrap();
    assert!(css.contains(&format!("{fade} .s.out{{clip-path:none}}")), "{css}");
}

#[test]
fn custom_curves_keep_the_presenters_limits() {
    let mut s = Session::new();
    let a = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 200})));
    let b = idv(&ex(&mut s, "frame.create", json!({"x": 200, "y": 0, "width": 100, "height": 200})));
    let go = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 10, "width": 20, "height": 20, "parent": a})));
    let easing = json!({"customBezier": {"x1": -0.5, "y1": -40, "x2": 1.5, "y2": 25}});
    ex(&mut s, "proto.interaction.add", json!({"id": go, "dest": b, "transition": {"type": "dissolve"}, "easing": easing}));
    let html = html_of(&ex(&mut s, "file.exportPrototypeHtml", json!({})));
    assert!(style(&html).contains("transition:transform 0.3s cubic-bezier(0,-10,1,10)"), "{}", style(&html));
}

#[test]
fn springs_play_sampled_over_their_settle_time_and_repeats_share_a_class() {
    let mut s = Session::new();
    let a = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 200})));
    let b = idv(&ex(&mut s, "frame.create", json!({"x": 200, "y": 0, "width": 100, "height": 200})));
    for y in [10, 50] {
        let go = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": y, "width": 20, "height": 20, "parent": a})));
        ex(
            &mut s,
            "proto.interaction.add",
            json!({"id": go, "dest": b, "transition": {"type": "moveIn", "direction": "bottom"}, "easing": "bouncy"}),
        );
    }
    let html = html_of(&ex(&mut s, "file.exportPrototypeHtml", json!({})));
    let css = style(&html);
    let home = screen(&html, 0);
    assert_eq!(home.matches("data-t=\"0\"").count(), 2, "the same transition is one class: {home}");
    let secs = (figcraft_doc::proto::Easing::Bouncy.seconds(300) * 1000.0).round() / 1000.0;
    assert!(css.contains(&format!("transition:transform {secs}s ease-out,")), "a fallback for browsers without linear(): {css}");
    assert!(css.contains(&format!("transition:transform {secs}s linear(0,")), "{css}");
    assert!(css.contains(".t0.from .in .m{transform:translate(0%,-100%)}"), "moving in downward starts above: {css}");
    assert!(!css.contains(".t0 .out .m"), "move in leaves the screen under it in place");
}

#[test]
fn pointer_links_play_their_transitions_and_hovering_its_reverse_as_it_ends() {
    let mut s = Session::new();
    let a = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 200})));
    let b = idv(&ex(&mut s, "frame.create", json!({"x": 200, "y": 0, "width": 100, "height": 200})));
    let enter = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 10, "width": 20, "height": 20, "parent": a})));
    let hover = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 50, "width": 20, "height": 20, "parent": a})));
    let push = json!({"type": "push", "direction": "left"});
    ex(&mut s, "proto.interaction.add", json!({"id": enter, "trigger": {"type": "mouseEnter"}, "dest": b, "transition": push}));
    ex(&mut s, "proto.interaction.add", json!({"id": hover, "trigger": {"type": "onHover"}, "dest": b, "transition": push}));

    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    let home = screen(&html_of(&r), 0).to_string();
    assert!(home.contains("<a data-enter=\"#s1\" data-enter-t=\"0\" data-enter-r=\"1\""), "{home}");
    assert!(home.contains("<a data-hover=\"#s1\" data-hover-t=\"0\" data-hover-r=\"1\""), "while hovering plays it, and its reverse: {home}");
    assert!(!r["warnings"].to_string().contains("transitions while hovering"), "{}", r["warnings"]);

    // Smart animate on while hovering plays too.
    ex(&mut s, "proto.interaction.remove", json!({"id": enter, "index": 0}));
    ex(&mut s, "proto.interaction.remove", json!({"id": hover, "index": 0}));
    ex(&mut s, "proto.interaction.add", json!({"id": hover, "trigger": {"type": "onHover"}, "dest": b, "transition": {"type": "smartAnimate"}}));
    let warnings = ex(&mut s, "file.exportPrototypeHtml", json!({}))["warnings"].to_string();
    assert!(!warnings.contains("transitions while hovering") && !warnings.contains("smart animate"), "{warnings}");
}

#[test]
fn a_delayed_back_changes_screens_instantly_and_a_clicked_one_plays_the_reverse() {
    let mut s = Session::new();
    let a = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 100})));
    let b = idv(&ex(&mut s, "frame.create", json!({"x": 200, "y": 0, "width": 100, "height": 100})));
    let go = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 10, "width": 20, "height": 20, "parent": a, "name": "Go"})));
    let back = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 10, "width": 20, "height": 20, "parent": b, "name": "Back"})));
    ex(&mut s, "proto.interaction.add", json!({"id": go, "dest": b, "transition": {"type": "push", "direction": "left"}}));
    ex(&mut s, "proto.interaction.add", json!({"id": back, "action": {"type": "back"}}));
    ex(&mut s, "proto.interaction.add", json!({"id": b, "trigger": {"type": "afterDelay", "ms": 1000}, "action": {"type": "back"}}));
    let html = html_of(&ex(&mut s, "file.exportPrototypeHtml", json!({})));
    // In with a push and back by hand, then in again and back after the delay.
    let scenario = "tap('s0', 'Go'); advance(100); tap('s1', 'Back'); step(500, 'byHand'); tap('s0', 'Go'); advance(600); step(2000, 'delayed');";
    let Some(r) = play_with(&html, scenario, true) else { return };

    let home = screen(&html, 0);
    let class = |attr: &str| format!("t{}", home[home.find(&format!("data-{attr}=\"")).unwrap() + 8..].split('"').next().unwrap());
    assert_eq!(r["byHand"]["played"], json!([class("t"), class("r")]), "a Back by hand plays the push reversed");
    assert_eq!(r["delayed"]["hash"], "", "the delay went back: {r}");
    assert_eq!(r["delayed"]["played"], json!([class("t"), class("r"), class("t")]), "the delayed Back plays no transition");
}

/// Home (`s0`) with buttons that set and toggle the boolean `open` and one that goes to On (`s1`)
/// if it holds, else to Off (`s2`); On and Off each have a Back button. Returns Home and the Set,
/// Toggle and Go buttons.
fn if_else_prototype(s: &mut Session) -> (NodeId, [NodeId; 3]) {
    let home = idv(&ex(s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 100, "name": "Home"})));
    let on = idv(&ex(s, "frame.create", json!({"x": 200, "y": 0, "width": 100, "height": 100, "name": "On"})));
    let off = idv(&ex(s, "frame.create", json!({"x": 400, "y": 0, "width": 100, "height": 100, "name": "Off"})));
    ex(s, "variable.createCollection", json!({"name": "State"}));
    ex(s, "variable.create", json!({"collection": "State", "name": "open", "type": "boolean", "value": false}));
    let button = |s: &mut Session, parent: NodeId, x: i64, name: &str| {
        idv(&ex(s, "shape.rectangle", json!({"x": x, "y": 10, "width": 20, "height": 20, "parent": parent, "name": name})))
    };
    let (set, toggle, go) = (button(s, home, 10, "Set"), button(s, home, 40, "Toggle"), button(s, home, 70, "Go"));
    ex(s, "proto.interaction.add", json!({"id": set, "action": {"type": "setVariable", "variable": "open", "value": true}}));
    ex(s, "proto.interaction.add", json!({"id": toggle, "action": {"type": "setVariable", "variable": "open", "expression": "not open"}}));
    ex(
        s,
        "proto.interaction.add",
        json!({"id": go, "action": {"type": "conditional", "blocks": [
            {"expression": "open == true", "actions": [{"type": "navigate", "dest": on}]},
            {"actions": [{"type": "navigate", "dest": off}]},
        ]}}),
    );
    for f in [on, off] {
        let back = idv(&ex(s, "shape.rectangle", json!({"x": 10, "y": 10, "width": 20, "height": 20, "parent": f, "name": "Back"})));
        ex(s, "proto.interaction.add", json!({"id": back, "action": {"type": "back"}}));
    }
    (home, [set, toggle, go])
}

/// The frame the presenter's actions navigate to when `node` is clicked, run on `doc` as the
/// presenter runs them on its copy.
fn presenter_click(doc: &mut figcraft_doc::Document, node: NodeId) -> Option<NodeId> {
    use figcraft_doc::proto::Action;
    let mut to = None;
    for a in doc.node(node).unwrap().interactions[0].actions.clone() {
        match a {
            Action::SetVariable { variable, value, expr } => assert!(crate::proto_run::set_variable(doc, node, &variable, &value, expr.as_ref())),
            Action::Conditional { blocks } => {
                for b in crate::proto_run::branch(doc, node, &blocks) {
                    if let Action::Navigate { dest, .. } = b {
                        to = Some(dest);
                    }
                }
            }
            other => panic!("{other:?}"),
        }
    }
    to
}

#[test]
fn set_variable_and_conditionals_run_in_the_page_script() {
    let mut s = Session::new();
    let (_, [set, toggle, go]) = if_else_prototype(&mut s);
    // The presenter: Off, then On after a toggle, Off after another, On after setting it twice.
    let mut doc = s.doc().unwrap().clone();
    let screens: Vec<_> = s.doc().unwrap().top_frames(s.page().unwrap());
    let mut seen = Vec::new();
    for clicks in [&[go][..], &[toggle, go], &[toggle, go], &[set, set, go]] {
        let to = clicks.iter().fold(None, |_, n| presenter_click(&mut doc, *n));
        seen.push(screens.iter().position(|f| Some(*f) == to).map(|i| format!("#s{i}")));
    }
    assert_eq!(seen, ["#s2", "#s1", "#s2", "#s1"].map(|h| Some(h.to_string())), "the presenter's branches");
    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    let html = html_of(&r);
    let home = screen(&html, 0);
    assert!(home.contains("href=\"#\" role=\"button\" data-run=\""), "the buttons run their actions: {home}");
    assert!(!html.contains("http://") && !html.contains("https://") && !html.contains("@font-face"), "no network or fonts");
    let warnings = r["warnings"].to_string();
    assert!(!warnings.contains("variables and conditionals"), "{warnings}");
    assert!(!warnings.contains("bound to variables"), "no layer shows the variable: {warnings}");

    let scenario = "tap('s0', 'Go'); step(10, 'elseBranch'); tap('s2', 'Back'); advance(20); \
                    tap('s0', 'Toggle'); tap('s0', 'Go'); step(30, 'toggledOn'); tap('s1', 'Back'); advance(40); \
                    tap('s0', 'Toggle'); tap('s0', 'Go'); step(50, 'toggledOff'); tap('s2', 'Back'); advance(60); \
                    tap('s0', 'Set'); tap('s0', 'Set'); tap('s0', 'Go'); step(70, 'set');";
    let Some(r) = play(&html, scenario) else { return };
    assert_eq!(r["elseBranch"]["hash"], "#s2", "open starts false: the else branch runs: {r}");
    assert_eq!(r["toggledOn"]["hash"], "#s1", "toggled on, the if branch runs: {r}");
    assert_eq!(r["toggledOff"]["hash"], "#s2", "toggled off again: {r}");
    assert_eq!(r["set"]["hash"], "#s1", "set to true stays true: {r}");
    assert_eq!(r["set"]["visits"], json!(["#s2", "", "#s1", "", "#s2", "", "#s1"]), "one screen change a click: {r}");
    let page: Vec<Value> = ["elseBranch", "toggledOn", "toggledOff", "set"].iter().map(|k| r[*k]["hash"].clone()).collect();
    assert_eq!(page, seen.iter().map(|h| json!(h)).collect::<Vec<_>>(), "the page takes the presenter's branches");
}

#[test]
fn text_bound_to_a_variable_the_prototype_changes_shows_it_as_text_out_of_the_picture() {
    let mut s = Session::new();
    let home = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 200, "height": 100, "name": "Home"})));
    ex(&mut s, "variable.createCollection", json!({"name": "State"}));
    ex(&mut s, "variable.create", json!({"collection": "State", "name": "count", "type": "number", "value": 0}));
    ex(&mut s, "variable.create", json!({"collection": "State", "name": "brand", "type": "color", "value": "#ff0000"}));
    ex(&mut s, "variable.create", json!({"collection": "State", "name": "still", "type": "string", "value": "Same"}));
    let count = idv(&ex(&mut s, "text.create", json!({"x": 20, "y": 30, "text": "0", "parent": home, "name": "Count"})));
    let still = idv(&ex(&mut s, "text.create", json!({"x": 20, "y": 60, "text": "Same", "parent": home, "name": "Still"})));
    ex(&mut s, "variable.bind", json!({"ids": [count], "field": "characters", "variable": "count"}));
    ex(&mut s, "variable.bind", json!({"ids": [still], "field": "characters", "variable": "still"}));
    let plus = idv(&ex(&mut s, "shape.rectangle", json!({"x": 150, "y": 10, "width": 20, "height": 20, "parent": home, "name": "Plus"})));
    ex(&mut s, "proto.interaction.add", json!({"id": plus, "action": {"type": "setVariable", "variable": "count", "expression": "count + 1"}}));
    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    let html = html_of(&r);
    let home_html = screen(&html, 0);
    let shows = &home_html[home_html.find("<div class=\"vx\">").expect("the counter as text of its own")..];
    let id = &s.doc().unwrap().variables.variables[0].id;
    assert!(shows.starts_with(&format!("<div class=\"vx\"><span data-v=\"{id}\" data-f=\"")), "{shows}");
    assert!(shows.contains("left:10.000%;top:30.000%") && shows.contains(">0</span>"), "in the layer's box, showing its value: {shows}");
    // Text bound to a variable nothing changes stays in the picture, selectable as before.
    assert!(home_html.contains(">Same</span>") && !shows.contains("Same"), "{home_html}");
    assert!(html.contains(".vx span{"), "{}", style(&html));
    assert!(html.contains("querySelectorAll('.vx span[data-v]')"), "the page's script shows the value when variables change");
    // The picture leaves the counter out: drawn without the text, it differs from one drawn with it.
    let without = img_src(home_html);
    ex(&mut s, "proto.interaction.remove", json!({"id": plus, "index": 0}));
    let html = html_of(&ex(&mut s, "file.exportPrototypeHtml", json!({})));
    assert!(!screen(&html, 0).contains("class=\"vx\""), "nothing changes the counter now: {}", screen(&html, 0));
    assert_ne!(img_src(screen(&html, 0)), without, "the counter is in the picture again");
    let warnings = r["warnings"].to_string();
    assert!(!warnings.contains("bound to variables"), "{warnings}");

    // A size bound to a variable the prototype changes keeps its look, and says so.
    let dot = idv(&ex(&mut s, "shape.rectangle", json!({"x": 100, "y": 60, "width": 10, "height": 10, "parent": home})));
    ex(&mut s, "variable.bind", json!({"ids": [dot], "field": "width", "variable": "count"}));
    ex(&mut s, "proto.interaction.add", json!({"id": plus, "action": {"type": "setVariable", "variable": "count", "expression": "count + 1"}}));
    let warnings = ex(&mut s, "file.exportPrototypeHtml", json!({}))["warnings"].to_string();
    assert!(warnings.contains("bound to variables the prototype changes"), "{warnings}");
}

#[test]
fn layers_whose_look_follows_a_variable_are_drawn_once_per_value_and_shown_by_it() {
    let mut s = Session::new();
    let home = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 200, "height": 100, "name": "Home"})));
    ex(&mut s, "variable.createCollection", json!({"name": "State"}));
    ex(&mut s, "variable.create", json!({"collection": "State", "name": "open", "type": "boolean", "value": false}));
    ex(&mut s, "variable.create", json!({"collection": "State", "name": "tint", "type": "color", "value": "#ff0000"}));
    ex(&mut s, "variable.create", json!({"collection": "State", "name": "label", "type": "string", "value": "Hi"}));
    let badge = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 10, "width": 20, "height": 20, "parent": home, "name": "Badge"})));
    ex(&mut s, "variable.bind", json!({"ids": [badge], "field": "visible", "variable": "open"}));
    let swatch = idv(&ex(&mut s, "shape.rectangle", json!({"x": 50, "y": 10, "width": 20, "height": 20, "parent": home, "name": "Swatch"})));
    ex(&mut s, "variable.bind", json!({"ids": [swatch], "field": "fills/0/color", "variable": "tint"}));
    let text = idv(&ex(&mut s, "text.create", json!({"x": 20, "y": 60, "text": "Hi", "parent": home, "name": "Label"})));
    ex(&mut s, "variable.bind", json!({"ids": [text], "field": "characters", "variable": "label"}));
    ex(&mut s, "variable.bind", json!({"ids": [text], "field": "fills/0/color", "variable": "tint"}));
    let go = idv(&ex(&mut s, "shape.rectangle", json!({"x": 150, "y": 10, "width": 20, "height": 20, "parent": home, "name": "Go"})));
    let actions = json!([
        {"type": "setVariable", "variable": "open", "expression": "not open"},
        {"type": "setVariable", "variable": "tint", "value": "#0000ff"},
        {"type": "setVariable", "variable": "label", "value": "Bye"},
    ]);
    ex(&mut s, "proto.interaction.add", json!({"id": go, "actions": actions}));
    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    let warnings = r["warnings"].to_string();
    assert!(!warnings.contains("bound to variables") && !warnings.contains("colour"), "{warnings}");
    let html = html_of(&r);
    let home_html = screen(&html, 0);
    let vars = &s.doc().unwrap().variables.variables;
    let (open, tint) = (&vars[0].id, &vars[1].id);
    let looks = |var: &str| home_html.matches(&format!("data-x=\"{var}\"")).count();
    // Shown only when open: one picture, off at first; the swatch in red (shown) and in blue.
    assert_eq!(looks(open), 1, "{home_html}");
    assert!(home_html.contains(&format!("<img class=\"vl\" alt=\"\" data-x=\"{open}\" data-k=\"true\"")), "{home_html}");
    assert_eq!(looks(tint), 2, "{home_html}");
    assert!(home_html.contains(&format!("<img class=\"vl on\" alt=\"\" data-x=\"{tint}\" data-k=\"&quot;#FF0000&quot;\"")), "{home_html}");
    assert!(home_html.contains("data-k=\"&quot;#0000FF&quot;\""), "{home_html}");
    // The text's colour follows the colour variable; the script sets colours as values.
    assert!(home_html.contains(&format!("data-c=\"{tint}\"")), "{home_html}");
    assert!(html.contains("\"#0000FF\""), "the colour the button sets is in the page's program");
    // The pictures of the screen leave the layers out: with nothing changing them, it differs.
    let without = img_src(home_html);
    ex(&mut s, "proto.interaction.remove", json!({"id": go, "index": 0}));
    let html = html_of(&ex(&mut s, "file.exportPrototypeHtml", json!({})));
    assert!(!screen(&html, 0).contains("class=\"vl"), "{}", screen(&html, 0));
    assert_ne!(img_src(screen(&html, 0)), without);
}

#[test]
fn variables_start_in_the_frames_modes_and_set_variable_mode_switches_them() {
    let mut s = Session::new();
    let home = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 100, "name": "Home"})));
    let dark = idv(&ex(&mut s, "frame.create", json!({"x": 200, "y": 0, "width": 100, "height": 100, "name": "Dark"})));
    let light = idv(&ex(&mut s, "frame.create", json!({"x": 400, "y": 0, "width": 100, "height": 100, "name": "Light"})));
    ex(&mut s, "variable.createCollection", json!({"name": "Theme", "modes": ["Light", "Dark"]}));
    ex(&mut s, "variable.create", json!({"collection": "Theme", "name": "level", "type": "number", "value": 1}));
    ex(&mut s, "variable.set", json!({"variable": "level", "mode": "Dark", "value": 2}));
    ex(&mut s, "variable.create", json!({"collection": "Theme", "name": "title", "type": "string", "value": "Day"}));
    ex(&mut s, "variable.setMode", json!({"ids": [home], "collection": "Theme", "mode": "Dark"}));
    let theme = s.doc().unwrap().variables.collections[0].clone();
    let light_mode = theme.modes.iter().find(|m| m.name == "Light").unwrap().id.clone();
    let button = |s: &mut Session, x: i64, name: &str| {
        idv(&ex(s, "shape.rectangle", json!({"x": x, "y": 10, "width": 20, "height": 20, "parent": home, "name": name})))
    };
    let (check, to_light, name) = (button(&mut s, 10, "Check"), button(&mut s, 40, "To light"), button(&mut s, 70, "Name"));
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": check, "action": {"type": "conditional", "blocks": [
            {"expression": "level == 2 and mode(Theme) == \"Dark\"", "actions": [{"type": "navigate", "dest": dark}]},
            {"expression": "title == \"Day 1\"", "actions": [{"type": "navigate", "dest": light}]},
        ]}}),
    );
    ex(&mut s, "proto.interaction.add", json!({"id": to_light, "action": {"type": "setVariableMode", "collection": theme.id, "mode": light_mode}}));
    // A number joins the text as the presenter writes it.
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": name, "action": {"type": "setVariable", "variable": "title", "expression": "\"Day \" + level"}}),
    );
    for f in [dark, light] {
        let back = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 10, "width": 20, "height": 20, "parent": f, "name": "Back"})));
        ex(&mut s, "proto.interaction.add", json!({"id": back, "action": {"type": "back"}}));
    }
    let html = html_of(&ex(&mut s, "file.exportPrototypeHtml", json!({})));
    let scenario = "tap('s0', 'Check'); step(10, 'dark'); tap('s1', 'Back'); advance(20); \
                    tap('s0', 'To light'); tap('s0', 'Check'); step(30, 'light'); \
                    tap('s0', 'Name'); tap('s0', 'Check'); step(40, 'named');";
    let Some(r) = play(&html, scenario) else { return };
    assert_eq!(r["dark"]["hash"], "#s1", "the frame's mode gives the starting values: {r}");
    assert_eq!(r["light"]["hash"], "", "in Light no block holds: {r}");
    assert_eq!(r["named"]["hash"], "#s2", "the text was set from the number in Light: {r}");
}

#[test]
fn mouse_enter_and_delays_run_their_variables_and_set_colours() {
    let mut s = Session::new();
    let (home, [.., go]) = if_else_prototype(&mut s);
    let hot = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 60, "width": 20, "height": 20, "parent": home, "name": "Hot"})));
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": hot, "trigger": {"type": "mouseEnter"}, "action": {"type": "setVariable", "variable": "open", "value": true}}),
    );
    // After a delay on Home, the conditional of the Go button runs by itself.
    let actions = s.doc().unwrap().node(go).unwrap().interactions[0].actions.clone();
    ex(&mut s, "proto.interaction.add", json!({"id": home, "trigger": {"type": "afterDelay", "ms": 1000}, "actions": actions}));
    ex(&mut s, "variable.create", json!({"collection": "State", "name": "tint", "type": "color", "value": "#ff0000"}));
    ex(&mut s, "proto.interaction.add", json!({"id": hot, "action": {"type": "setVariable", "variable": "tint", "value": "#00ff00"}}));
    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    let html = html_of(&r);
    assert!(screen(&html, 0).contains("<a hidden data-after=\"1000\" href=\"#\" role=\"button\" data-run=\""), "{html}");
    assert!(!r["warnings"].to_string().contains("colour"), "colour variables play: {}", r["warnings"]);

    let Some(r) = play(&html, "point('s0', 'Hot'); step(1000, 'delayed');") else { return };
    assert_eq!(r["delayed"]["hash"], "#s1", "mouse enter set the variable the delay's conditional reads: {r}");
}

#[test]
fn mouse_down_mouse_up_and_click_run_in_the_presenters_order() {
    let mut s = Session::new();
    let (home, [.., go]) = if_else_prototype(&mut s);
    let layer = |s: &mut Session, y: i64, name: &str| {
        idv(&ex(s, "shape.rectangle", json!({"x": 10, "y": y, "width": 20, "height": 20, "parent": home, "name": name})))
    };
    let (mixed, up) = (layer(&mut s, 40, "Mixed"), layer(&mut s, 70, "Up"));
    // The click comes first in the list, but mouse down runs first when the layer is pressed.
    let branch = s.doc().unwrap().node(go).unwrap().interactions[0].actions.clone();
    ex(&mut s, "proto.interaction.add", json!({"id": mixed, "actions": branch}));
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": mixed, "trigger": {"type": "mouseDown"}, "action": {"type": "setVariable", "variable": "open", "value": true}}),
    );
    // A mouse up that does something keeps the click from running.
    let on = s.doc().unwrap().top_frames(s.page().unwrap())[1];
    ex(&mut s, "proto.interaction.add", json!({"id": up, "action": {"type": "navigate", "dest": on}}));
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": up, "trigger": {"type": "mouseUp"}, "action": {"type": "setVariable", "variable": "open", "value": false}}),
    );
    let html = html_of(&ex(&mut s, "file.exportPrototypeHtml", json!({})));
    let scenario = "tap('s0', 'Mixed'); step(10, 'mixed'); tap('s1', 'Back'); advance(20); tap('s0', 'Up'); step(30, 'up'); \
                    tap('s0', 'Go'); step(40, 'reset');";
    let Some(r) = play(&html, scenario) else { return };
    assert_eq!(r["mixed"]["hash"], "#s1", "mouse down set the variable before the click's conditional read it: {r}");
    assert_eq!(r["up"]["hash"], "", "the mouse up did something, so the click didn't run: {r}");
    assert_eq!(r["reset"]["hash"], "#s2", "the mouse up set it back: {r}");

    // With the mouse, mouse down acts on the press and mouse up on the release.
    let scenario = "press('s0', 'Mixed'); release(); step(10, 'dragged'); tap('s0', 'Go'); step(20, 'afterDrag'); tap('s1', 'Back'); \
                    advance(30); mclick('s0', 'Up'); step(40, 'mouseUp'); mclick('s0', 'Mixed'); step(50, 'mouseMixed');";
    let Some(r) = play(&html, scenario) else { return };
    assert_eq!(r["dragged"]["hash"], "", "released outside the layer: no click: {r}");
    assert_eq!(r["afterDrag"]["hash"], "#s1", "but the press set the variable: {r}");
    assert_eq!(r["mouseUp"]["hash"], "", "the mouse up did something, so the click didn't run: {r}");
    assert_eq!(r["mouseMixed"]["hash"], "#s1", "the press set it before the click read it: {r}");
}

#[test]
fn a_hover_that_only_sets_variables_keeps_them_until_the_pointer_leaves() {
    let mut s = Session::new();
    let (home, [.., go]) = if_else_prototype(&mut s);
    let hold = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 60, "width": 20, "height": 20, "parent": home, "name": "Hold"})));
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": hold, "trigger": {"type": "onHover"}, "action": {"type": "setVariable", "variable": "open", "value": true}}),
    );
    let branch = s.doc().unwrap().node(go).unwrap().interactions[0].actions.clone();
    ex(&mut s, "proto.interaction.add", json!({"id": hold, "actions": branch}));
    // On the screen the click goes to, a layer that goes to Off only while `open` holds.
    let frames = s.doc().unwrap().top_frames(s.page().unwrap());
    let check = idv(&ex(&mut s, "shape.rectangle", json!({"x": 50, "y": 50, "width": 20, "height": 20, "parent": frames[1], "name": "Check"})));
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": check, "action": {"type": "conditional", "blocks": [{"expression": "open", "actions": [{"type": "navigate", "dest": frames[2]}]}]}}),
    );
    let html = html_of(&ex(&mut s, "file.exportPrototypeHtml", json!({})));
    let scenario = "point('s0', 'Hold'); point(); tap('s0', 'Hold'); step(10, 'left'); tap('s2', 'Back'); advance(20); \
                    point('s0', 'Hold'); tap('s0', 'Hold'); step(30, 'hovering'); tap('s1', 'Check'); step(40, 'kept');";
    let Some(r) = play(&html, scenario) else { return };
    assert_eq!(r["left"]["hash"], "#s2", "leaving put the value back: {r}");
    assert_eq!(r["hovering"]["hash"], "#s1", "the click while hovering reads the hover's value: {r}");
    assert_eq!(r["hovering"]["hover"], Value::Null, "the hover shows no screen: {r}");
    assert_eq!(r["kept"]["hash"], "#s2", "the screen change ended the hover and kept its value, as in the presenter: {r}");
}

#[test]
fn text_operands_over_a_mebibyte_give_no_value_as_in_proto_evaluate() {
    let mut s = Session::new();
    let (_, [.., go]) = if_else_prototype(&mut s);
    ex(&mut s, "variable.create", json!({"collection": "State", "name": "long", "type": "string", "value": "a".repeat(600_000)}));
    let cond = "long + long != \"\"";
    assert!(s.execute("proto.evaluate", &json!({"expression": cond})).is_err(), "1.2 MB of operands give no value");
    let frames = s.doc().unwrap().top_frames(s.page().unwrap());
    ex(
        &mut s,
        "proto.interaction.set",
        json!({"id": go, "index": 0, "action": {"type": "conditional", "blocks": [
            {"expression": cond, "actions": [{"type": "navigate", "dest": frames[1]}]},
            {"actions": [{"type": "navigate", "dest": frames[2]}]},
        ]}}),
    );
    let html = html_of(&ex(&mut s, "file.exportPrototypeHtml", json!({})));
    let Some(r) = play(&html, "tap('s0', 'Go'); step(10, 'go');") else { return };
    assert_eq!(r["go"]["hash"], "#s2", "the condition doesn't hold: the else branch: {r}");
}

#[test]
fn while_hovering_shows_the_screen_its_conditional_picks_and_puts_variables_back() {
    let mut s = Session::new();
    let (home, _) = if_else_prototype(&mut s);
    let peek = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 60, "width": 20, "height": 20, "parent": home, "name": "Peek"})));
    let frames = s.doc().unwrap().top_frames(s.page().unwrap());
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": peek, "trigger": {"type": "onHover"}, "actions": [
            {"type": "setVariable", "variable": "open", "expression": "not open"},
            {"type": "conditional", "blocks": [
                {"expression": "open", "actions": [{"type": "navigate", "dest": frames[1]}, {"type": "back"}]},
                {"actions": [{"type": "navigate", "dest": frames[2]}]},
            ]},
        ]}),
    );
    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    let html = html_of(&r);
    assert!(screen(&html, 0).contains("data-hover-run=\""), "{html}");
    assert!(r["warnings"].to_string().contains("back and open link while hovering"), "{}", r["warnings"]);
    let scenario = "point('s0', 'Peek'); step(10, 'first'); point(); step(20, 'left'); point('s0', 'Peek'); step(30, 'again'); point(); \
                    tap('s0', 'Toggle'); point('s0', 'Peek'); step(40, 'toggled'); point(); tap('s0', 'Go'); step(50, 'after');";
    let Some(r) = play(&html, scenario) else { return };
    assert_eq!(r["first"]["hover"], "s1", "the hover toggled open to true: the if branch: {r}");
    assert_eq!(r["left"]["hover"], Value::Null, "leaving ends the hover: {r}");
    assert_eq!(r["again"]["hover"], "s1", "the variable went back when the hover ended: {r}");
    assert_eq!(r["toggled"]["hover"], "s2", "with open true, the hover's toggle makes it false: the else branch: {r}");
    assert_eq!(r["after"]["hash"], "#s1", "the click's toggle stays after the hover: {r}");
    assert_eq!(r["after"]["visits"], json!(["#s1"]), "hovering makes no history entry: {r}");
}

#[test]
fn text_order_and_big_numbers_match_the_presenters_expressions() {
    let mut s = Session::new();
    let (home, _) = if_else_prototype(&mut s);
    let on = s.doc().unwrap().top_frames(s.page().unwrap())[1];
    ex(&mut s, "variable.create", json!({"collection": "State", "name": "glyph", "type": "string", "value": "\u{1D49C}"}));
    ex(&mut s, "variable.create", json!({"collection": "State", "name": "big", "type": "number", "value": 1.5e22}));
    ex(&mut s, "variable.create", json!({"collection": "State", "name": "text", "type": "string", "value": ""}));
    // A letter outside the Basic Multilingual Plane sorts after U+FF61 by code point (before it by
    // UTF-16 unit), and a big number joins as all its digits, as the presenter has them.
    let (order, digits) = ("glyph > \"\u{FF61}\"", "text == \"15000000000000000000000\"");
    assert_eq!(ex(&mut s, "proto.evaluate", json!({"expression": order}))["value"]["value"], true);
    let mut doc = s.doc().unwrap().clone();
    let text = doc.variables.get("text").unwrap().id.clone();
    let expr = figcraft_doc::proto::Expr::parse("\"\" + big", &doc.variables).unwrap();
    assert!(crate::proto_run::set_variable(&mut doc, home, &text, &Value::Null, Some(&expr)));
    assert_eq!(doc.variables.resolve(&text, &Default::default()), Some(figcraft_doc::VariableValue::String("15000000000000000000000".into())));

    let layer = |s: &mut Session, y: i64, name: &str| {
        idv(&ex(s, "shape.rectangle", json!({"x": 10, "y": y, "width": 20, "height": 20, "parent": home, "name": name})))
    };
    let (cmp, join) = (layer(&mut s, 40, "Compare"), layer(&mut s, 70, "Join"));
    let if_then = |cond: &str| json!({"type": "conditional", "blocks": [{"expression": cond, "actions": [{"type": "navigate", "dest": on}]}]});
    ex(&mut s, "proto.interaction.add", json!({"id": cmp, "action": if_then(order)}));
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": join, "actions": [{"type": "setVariable", "variable": "text", "expression": "\"\" + big"}, if_then(digits)]}),
    );
    let html = html_of(&ex(&mut s, "file.exportPrototypeHtml", json!({})));
    let scenario = "tap('s0', 'Compare'); step(10, 'order'); tap('s1', 'Back'); advance(20); tap('s0', 'Join'); step(30, 'digits');";
    let Some(r) = play(&html, scenario) else { return };
    assert_eq!(r["order"]["hash"], "#s1", "text compares by code point: {r}");
    assert_eq!(r["digits"]["hash"], "#s1", "a big number joins without an exponent: {r}");
}

#[test]
fn on_drag_and_while_pressing_become_handlers_of_the_page_script() {
    let mut s = Session::new();
    let a = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 100, "name": "Home"})));
    let b = idv(&ex(&mut s, "frame.create", json!({"x": 200, "y": 0, "width": 100, "height": 100, "name": "Next"})));
    let c = idv(&ex(&mut s, "frame.create", json!({"x": 400, "y": 0, "width": 100, "height": 100, "name": "Peek"})));
    let layer = |s: &mut Session, parent: NodeId, x: i64, y: i64, name: &str| {
        idv(&ex(s, "shape.rectangle", json!({"x": x, "y": y, "width": 20, "height": 20, "parent": parent, "name": name})))
    };
    let (swipe, hold) = (layer(&mut s, a, 40, 40, "Swipe"), layer(&mut s, a, 0, 0, "Hold"));
    let (web, odd) = (layer(&mut s, a, 70, 70, "Web"), layer(&mut s, a, 0, 70, "Odd"));
    let back = layer(&mut s, b, 40, 40, "Back");
    let add = |s: &mut Session, id: NodeId, trigger: &str, action: Value, transition: Value| {
        ex(s, "proto.interaction.add", json!({"id": id, "trigger": {"type": trigger}, "action": action, "transition": transition}));
    };
    let instant = || json!({"type": "instant"});
    add(&mut s, swipe, "onDrag", json!({"type": "navigate", "dest": b}), json!({"type": "push", "direction": "left"}));
    add(&mut s, swipe, "onClick", json!({"type": "navigate", "dest": c}), instant());
    add(&mut s, hold, "onPress", json!({"type": "navigate", "dest": c}), instant());
    add(&mut s, web, "onDrag", json!({"type": "openUrl", "url": "https://example.com/drag", "newTab": true}), instant());
    add(&mut s, back, "onDrag", json!({"type": "back"}), instant());
    // A drag opens an overlay; what the page still can't play on these triggers stays reported.
    add(&mut s, odd, "onDrag", json!({"type": "openOverlay", "dest": c}), instant());
    add(&mut s, odd, "onPress", json!({"type": "back"}), json!({"type": "dissolve"}));

    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    let html = html_of(&r);
    let home = screen(&html, 0);
    assert!(home.contains("<a data-drag-d=\"l\" data-drag=\"#s1\" data-drag-t=\""), "a drag left pushes to Next: {home}");
    assert!(home.contains("href=\"#s2\""), "and a click on the same layer opens Peek: {home}");
    assert!(home.contains("<a data-press=\"#s2\" aria-label=\"Hold\""), "while pressing shows Peek: {home}");
    assert!(home.contains("data-drag=\"https://example.com/drag\" data-drag-blank"), "{home}");
    assert!(screen(&html, 1).contains("<a data-drag=\"back\""), "{}", screen(&html, 1));
    // (The drag on Odd opens its overlay.)
    for js in [
        "data-drag=\"ov:0\"",
        "addEventListener('pointerdown'",
        "act(a,'drag')",
        "Math.hypot(x,y)<=6",
        "h={a,p:1,s,v:sv,b:d.pressR}",
        "'pointercancel',lift",
        "{passive:false}",
    ] {
        assert!(html.contains(js), "the script handles drags and presses: {js}");
    }
    assert!(!html.contains("http://") && !html.contains("@font-face"), "no network or fonts");
    let warnings = r["warnings"].to_string();
    for w in ["On drag", "While pressing"] {
        assert!(!warnings.contains(w), "{w} is exported: {warnings}");
    }
    for w in ["back and open link while pressing", "new tabs from a drag"] {
        assert!(warnings.contains(w), "{w}: {warnings}");
    }

    let scenario = "hold('s0', 'Swipe'); drag(-4, 0); step(10, 'small'); drag(-20, 3); lift(); tap('s0', 'Swipe'); step(20, 'dragged'); \
                    hold('s1', 'Back', 'touch'); drag(2, 30, 'touch'); lift('touch'); step(30, 'back'); \
                    hold('s0', 'Swipe'); drag(20, 0); lift(); step(40, 'wrongWay'); \
                    hold('s0', 'Hold'); step(50, 'pressing'); drag(60, 60); step(60, 'moved'); lift(); step(70, 'released'); \
                    hold('s0', 'Hold', 'touch'); step(80, 'touchPress'); lift('touch'); step(90, 'touchReleased'); \
                    hold('s0', 'Web'); drag(0, -10); lift(); step(100, 'web'); tap('s0', 'Swipe'); step(110, 'click');";
    let Some(r) = play(&html, scenario) else { return };
    assert_eq!(r["small"]["hash"], "", "a move within the threshold is no drag yet: {r}");
    assert_eq!(r["dragged"]["hash"], "#s1", "the drag its transition's way follows the link, and is no click: {r}");
    assert_eq!(r["back"]["hash"], "", "a touch drag goes back: {r}");
    assert_eq!(r["wrongWay"]["visits"], json!(["#s1", ""]), "a drag the other way starts nothing: {r}");
    assert_eq!(r["pressing"]["hover"], "s2", "pressing shows its screen: {r}");
    assert_eq!(r["moved"]["hover"], "s2", "wherever the pointer goes while it lasts: {r}");
    assert_eq!(r["released"]["hover"], Value::Null, "the release returns to the screen it came from: {r}");
    assert_eq!(r["released"]["visits"], json!(["#s1", ""]), "pressing makes no history entry: {r}");
    assert_eq!(r["touchPress"]["hover"], "s2", "a finger presses too: {r}");
    assert_eq!(r["touchReleased"]["hover"], Value::Null, "{r}");
    assert_eq!(r["web"]["opened"], json!(["https://example.com/drag"]), "a drag opens its web link: {r}");
    assert_eq!(r["click"]["hash"], "#s2", "a press without a move is still a click: {r}");
}

#[test]
fn interrupted_presses_end_and_drags_keep_delays_and_scrolling_the_other_way() {
    let mut s = Session::new();
    let home = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 100, "name": "Home"})));
    let next = idv(&ex(&mut s, "frame.create", json!({"x": 200, "y": 0, "width": 100, "height": 100, "name": "Next"})));
    let peek = idv(&ex(&mut s, "frame.create", json!({"x": 400, "y": 0, "width": 100, "height": 100, "name": "Peek"})));
    // Home scrolls down through content three times its height.
    ex(&mut s, "shape.rectangle", json!({"x": 0, "y": 0, "width": 100, "height": 300, "parent": home}));
    ex(&mut s, "node.set", json!({"ids": [home], "props": {"overflow": "vertical"}}));
    let layer = |s: &mut Session, x: i64, name: &str| {
        idv(&ex(s, "shape.rectangle", json!({"x": x, "y": 10, "width": 40, "height": 40, "parent": home, "name": name})))
    };
    let (hold, swipe) = (layer(&mut s, 0, "Hold"), layer(&mut s, 50, "Swipe"));
    ex(&mut s, "proto.interaction.add", json!({"id": hold, "trigger": {"type": "onPress"}, "dest": peek}));
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": swipe, "trigger": {"type": "onDrag"}, "dest": next, "transition": {"type": "push", "direction": "left"}}),
    );
    ex(&mut s, "proto.interaction.add", json!({"id": home, "trigger": {"type": "afterDelay", "ms": 1000}, "dest": next}));
    let html = html_of(&ex(&mut s, "file.exportPrototypeHtml", json!({})));
    assert!(screen(&html, 0).contains("<div class=\"v m\""), "Home scrolls: {}", screen(&html, 0));

    // A held pointer's release reaches the page wherever it happens (`lift()` with no layer under
    // it); losing the pointer ends the press too, without the window losing the focus or the
    // mouse coming back.
    let scenario = "hold('s0', 'Hold'); out.pressCaptured = captured === pid; drag(-200, -200); step(5, 'dragAway'); lift(); step(8, 'liftedAway'); \
                    hold('s0', 'Hold'); lose(); step(9, 'lost'); \
                    hold('s0', 'Hold'); step(10, 'held'); drag(1, 1, 'mouse', 0); step(20, 'releasedOutside'); \
                    hold('s0', 'Hold'); step(30, 'heldAgain'); blur(); step(40, 'blurred'); captured = null; \
                    hold('s0', 'Swipe', 'touch'); out.dragCaptured = captured; out.scrollDown = touch(2, 20); out.swipeLeft = touch(-20, 2); lift('touch'); \
                    hold('s0', 'Swipe'); drag(0, 30); step(1000, 'delayDuringDrag'); lift();";
    let Some(r) = play(&html, scenario) else { return };
    assert_eq!(r["pressCaptured"], true, "while pressing holds the pointer: {r}");
    assert_eq!(r["dragAway"]["hover"], "s2", "out of the window, the press lasts: {r}");
    assert_eq!(r["liftedAway"]["hover"], Value::Null, "its release there ends it: {r}");
    assert_eq!(r["lost"]["hover"], Value::Null, "losing the pointer ends the press: {r}");
    assert_eq!(r["dragCaptured"], Value::Null, "a press that shows no screen keeps its click's target: {r}");
    assert_eq!(r["held"]["hover"], "s2", "{r}");
    assert_eq!(r["releasedOutside"]["hover"], Value::Null, "a mouse back with its button up ended the press: {r}");
    assert_eq!(r["heldAgain"]["hover"], "s2", "{r}");
    assert_eq!(r["blurred"]["hover"], Value::Null, "the window losing the focus ended the press: {r}");
    assert_eq!(r["scrollDown"], false, "a finger moving down on a swipe-left layer still scrolls: {r}");
    assert_eq!(r["swipeLeft"], true, "moving left it drags, without scrolling: {r}");
    assert_eq!(r["delayDuringDrag"]["hash"], "#s1", "a delay running out during a drag still follows its link: {r}");
}

#[test]
fn a_press_drags_nothing_of_a_screen_that_changed_before_the_drag() {
    let mut s = Session::new();
    let home = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 100, "name": "Home"})));
    let next = idv(&ex(&mut s, "frame.create", json!({"x": 200, "y": 0, "width": 100, "height": 100, "name": "Next"})));
    let peek = idv(&ex(&mut s, "frame.create", json!({"x": 400, "y": 0, "width": 100, "height": 100, "name": "Peek"})));
    let swipe = idv(&ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 10, "width": 40, "height": 40, "parent": home, "name": "Swipe"})));
    ex(&mut s, "proto.interaction.add", json!({"id": swipe, "trigger": {"type": "onDrag"}, "dest": peek}));
    ex(&mut s, "proto.interaction.add", json!({"id": home, "trigger": {"type": "afterDelay", "ms": 1000}, "dest": next}));
    let html = html_of(&ex(&mut s, "file.exportPrototypeHtml", json!({})));
    let scenario = "advance(900); hold('s0', 'Swipe', 'touch'); step(1000, 'delayed'); out.kept = touch(0, 30); drag(0, 30, 'touch'); \
                    lift('touch'); step(1100, 'dragged');";
    let Some(r) = play(&html, scenario) else { return };
    assert_eq!(r["delayed"]["hash"], "#s1", "the delay changed screens under the press: {r}");
    assert_eq!(r["kept"], false, "the finger scrolls: no drag of the screen gone is under it: {r}");
    assert_eq!(r["dragged"]["visits"], json!(["#s1"]), "the drag didn't follow the link of the screen gone: {r}");
}

#[test]
fn on_drag_and_while_pressing_run_their_variables_and_pressing_puts_them_back() {
    let mut s = Session::new();
    let (home, _) = if_else_prototype(&mut s);
    let frames = s.doc().unwrap().top_frames(s.page().unwrap());
    let layer = |s: &mut Session, y: i64, name: &str| {
        idv(&ex(s, "shape.rectangle", json!({"x": 10, "y": y, "width": 20, "height": 20, "parent": home, "name": name})))
    };
    let (peek, swipe) = (layer(&mut s, 40, "Peek"), layer(&mut s, 70, "Swipe"));
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": peek, "trigger": {"type": "onPress"}, "actions": [
            {"type": "setVariable", "variable": "open", "expression": "not open"},
            {"type": "conditional", "blocks": [
                {"expression": "open", "actions": [{"type": "navigate", "dest": frames[1]}]},
                {"actions": [{"type": "navigate", "dest": frames[2]}]},
            ]},
        ]}),
    );
    ex(
        &mut s,
        "proto.interaction.add",
        json!({"id": swipe, "trigger": {"type": "onDrag"}, "action": {"type": "setVariable", "variable": "open", "value": true}}),
    );
    let html = html_of(&ex(&mut s, "file.exportPrototypeHtml", json!({})));
    let home = screen(&html, 0);
    assert!(home.contains("data-press-run=\"") && home.contains("data-drag-run=\""), "{home}");
    let scenario = "hold('s0', 'Peek'); step(10, 'first'); lift(); step(20, 'released'); hold('s0', 'Peek'); step(30, 'again'); lift(); \
                    hold('s0', 'Swipe'); drag(0, 10); lift(); advance(40); hold('s0', 'Peek'); step(50, 'afterDrag'); lift(); \
                    advance(60); tap('s0', 'Go'); step(70, 'go');";
    let Some(r) = play(&html, scenario) else { return };
    assert_eq!(r["first"]["hover"], "s1", "the press toggled open to true: {r}");
    assert_eq!(r["released"]["hover"], Value::Null, "{r}");
    assert_eq!(r["again"]["hover"], "s1", "the release put the variable back: {r}");
    assert_eq!(r["afterDrag"]["hover"], "s2", "the drag set open, which the press toggles off: {r}");
    assert_eq!(r["go"]["hash"], "#s1", "the drag's value stays: {r}");
}

/// Pictures kept by name, as a site keeps them.
#[derive(Default)]
struct Site(Vec<String>);

impl crate::Assets for Site {
    fn put(&mut self, _bytes: Vec<u8>, _mime: &str) -> crate::Result<String> {
        self.0.push(format!("a/{}.png", self.0.len()));
        Ok(self.0.last().cloned().unwrap_or_default())
    }
}

#[test]
fn a_page_exported_again_draws_only_the_screens_that_changed() {
    let mut s = Session::new();
    let a = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 200, "name": "Home"})));
    idv(&ex(&mut s, "frame.create", json!({"x": 200, "y": 0, "width": 100, "height": 200, "name": "Details"})));
    let page = s.page().unwrap();
    let (mut site, mut cache) = (Site::default(), crate::ScreenCache::default());
    let first = crate::prototype_page(s.doc().unwrap(), page, &mut site, &mut cache).unwrap();
    assert_eq!(cache.drawn, first.frames, "the first export draws every screen");
    assert!(first.html.contains("src=\"a/0.png\"") && !first.html.contains("data:image"), "pictures load from where the site keeps them");
    let again = crate::prototype_page(s.doc().unwrap(), page, &mut site, &mut cache).unwrap();
    assert_eq!(cache.drawn, 0, "nothing changed");
    assert_eq!(again.html, first.html);
    ex(&mut s, "shape.rectangle", json!({"x": 10, "y": 10, "width": 20, "height": 20, "parent": a}));
    let edited = crate::prototype_page(s.doc().unwrap(), page, &mut site, &mut cache).unwrap();
    assert_eq!(cache.drawn, 1, "only the screen with the new layer");
    assert_ne!(edited.html, first.html);
}

#[test]
fn a_screens_text_is_there_to_select_line_by_line_over_its_picture() {
    let mut s = Session::new();
    let a = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 200, "height": 200, "name": "Home"})));
    ex(&mut s, "text.create", json!({"text": "Tagihan & <bulan> ini", "parent": a, "x": 20, "y": 30, "props": {"fontSize": 20}}));
    let wrapped = idv(&ex(
        &mut s,
        "text.create",
        json!({"text": "Kamar 101 Kamar 102 Kamar 103 Kamar 104", "parent": a, "x": 20, "y": 100, "props": {"fontSize": 16}}),
    ));
    ex(&mut s, "node.set", json!({"ids": [wrapped], "props": {"textAutoResize": "height", "width": 80}}));
    let hidden = idv(&ex(&mut s, "text.create", json!({"text": "Rahasia", "parent": a, "x": 20, "y": 160})));
    ex(&mut s, "node.set", json!({"ids": [hidden], "props": {"visible": false}}));
    let html = html_of(&ex(&mut s, "file.exportPrototypeHtml", json!({})));
    let home = screen(&html, 0);
    let words = &home[home.find("<div class=\"tx\">").expect("the screen's text")..];
    assert!(words.contains(">Tagihan &amp; &lt;bulan&gt; ini</span>"), "escaped: {words}");
    let spans = words.matches("<span").count();
    assert!(spans >= 3, "a line each, the wrapped text on more than one: {words}");
    assert!(!words.contains("Rahasia"), "hidden text stays hidden");
    assert!(home.find("<div class=\"tx\">").unwrap() > home.find("class=\"m\"").unwrap(), "over the picture");
    assert!(html.contains("s.dataset.k"), "the script that sizes it");
}

/// The number after `key` in `text` (a style's percentage or length).
fn number_after(text: &str, key: &str) -> f64 {
    let rest = &text[text.find(key).unwrap_or_else(|| panic!("{key} in {text}")) + key.len()..];
    rest[..rest.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).unwrap_or(rest.len())].parse().unwrap()
}

#[test]
fn the_device_layout_draws_the_device_round_a_screen_its_frames_scroll_in() {
    let mut s = Session::new();
    let a = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 402, "height": 1500, "name": "Feed"})));
    ex(&mut s, "frame.create", json!({"x": 500, "y": 0, "width": 300, "height": 500, "name": "Small"}));
    ex(&mut s, "shape.rectangle", json!({"x": 0, "y": 0, "width": 402, "height": 1500, "parent": a}));
    ex(&mut s, "proto.settings", json!({"device": "iPhone 17"}));
    let page = s.page().unwrap();
    let device = |s: &Session| {
        crate::prototype_page_as(s.doc().unwrap(), page, crate::ProtoLayout::Device, &mut crate::Inline, &mut crate::ScreenCache::default())
            .unwrap()
            .html
    };
    let html = device(&s);
    let shell = &html[html.find("<div class=\"dv").expect("the device round the screens")..];
    let body = &shell[shell.find("<svg class=\"b0\"").expect("its body")..shell.find("<svg class=\"b1\"").unwrap()];
    assert!(body.matches("<path ").count() >= 3, "a body, its glass and its buttons: {body}");
    // The screen sits inside the body (its place is the shell's, without and with the bars).
    let style = &shell[..shell.find('>').unwrap()];
    let (l, t, w, h) = (number_after(style, "--sl0:"), number_after(style, "--st0:"), number_after(style, "--sw0:"), number_after(style, "--sh0:"));
    assert!(l > 0.0 && t > 0.0 && w < 100.0 && h < 100.0 && l + w < 100.0 && t + h < 100.0, "the screen inside the body: {style}");
    assert!(number_after(style, "--sr0:") > 0.0, "a phone's screen has round corners: {style}");
    assert!(shell.contains("class=\"gl b0\""), "the camera over the screen");
    let scr = &shell[shell.find("<div class=\"scr\"").expect("its screen")..];
    // Screens sit in the screen box: the tall one scrolls in the device's screen, the small one
    // takes its share of it.
    assert!(scr.contains("<section id=\"s0\""), "{scr}");
    let feed = screen(&html, 0);
    assert!(feed.contains("width:100%;aspect-ratio:402.00/874.00") && feed.contains("class=\"v m\""), "{feed}");
    assert!(number_after(screen(&html, 1), "style=\"width:") < 100.0, "{}", screen(&html, 1));

    // Turned to landscape the device is wider than tall; a responsive prototype's frames take
    // the screen's size.
    ex(&mut s, "proto.settings", json!({"rotation": "landscape", "responsive": true}));
    let html = device(&s);
    let shell = &html[html.find("<div class=\"dv").unwrap()..];
    let ratio = &shell[shell.find("--ar0:").unwrap() + 6..];
    let (dw, dh): (f64, f64) = {
        let (a, b) = ratio[..ratio.find(';').unwrap()].split_once('/').unwrap();
        (a.parse().unwrap(), b.parse().unwrap())
    };
    assert!(dw > dh, "landscape: {shell}");
    assert!(screen(&html, 1).contains("style=\"width:100%"), "the small frame fills the screen: {}", screen(&html, 1));

    // A custom size is just a screen.
    ex(&mut s, "proto.settings", json!({"device": "Custom size", "rotation": "portrait"}));
    let html = device(&s);
    assert!(html.contains("<div class=\"scr\"") && !html.contains("<path "), "no body for a custom size");
    assert!(!html.contains("class=\"bt\""), "nor bars to show");
}

#[test]
fn a_devices_system_bars_keep_their_room_from_the_page_on_a_phone_and_a_desktop_which_a_button_shows() {
    let mut s = Session::new();
    ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 402, "height": 874, "name": "Home"}));
    ex(&mut s, "proto.settings", json!({"device": "iPhone 17"}));
    let page = s.page().unwrap();
    let device = |s: &Session| {
        crate::prototype_page_as(s.doc().unwrap(), page, crate::ProtoLayout::Device, &mut crate::Inline, &mut crate::ScreenCache::default())
            .unwrap()
            .html
    };
    let state = |html: &str, key: &str| number_after(&html[html.find("<div class=\"dv").unwrap()..], key);
    let svg = |html: &str, class: &str| {
        let at = &html[html.find(&format!("<svg class=\"{class}\"")).unwrap()..];
        at[..at.find("</svg>").unwrap()].to_string()
    };
    // A phone: the page lies between the status bar and the home bar, which cover none of it,
    // and the bands they keep take the screen's colour.
    let html = device(&s);
    assert!(svg(&html, "gl b1").contains(">9:41</text>") && !svg(&html, "gl b0").contains("9:41"), "{html}");
    assert!(state(&html, "--st1:") > state(&html, "--st0:"), "the page starts below the status bar");
    assert!(state(&html, "--st1:") + state(&html, "--sh1:") < state(&html, "--st0:") + state(&html, "--sh0:"), "and ends above the home bar");
    assert!(html.contains("<div class=\"bd\"></div>") && html.contains("data-bg=\"#"), "the bands follow each screen's colour");
    assert!(html.contains("<button type=\"button\" class=\"bt\" aria-pressed=\"false\">Safe area</button>"));
    assert!(!html.contains("<body class=\"bars\""), "off until asked for");
    assert!(html.contains("data-ink=\"#"), "the bars' ink follows each screen");
    // A desktop: the browser at the top of the screen and the task bar at its bottom take part of
    // it from the page, and the device keeps its size.
    let r = ex(&mut s, "proto.settings", json!({"device": "Desktop", "systemBars": true}));
    assert_eq!(r["bars"], "browser preview", "{r}");
    let html = device(&s);
    assert!(html.contains("<body class=\"bars\""), "on as the file says");
    assert!(html.contains(">Browser preview</button>"));
    assert_eq!(state(&html, "--ar0:"), state(&html, "--ar1:"), "the device keeps its size");
    assert!(state(&html, "--st1:") > state(&html, "--st0:"), "the page sits under the browser's bars");
    assert!(state(&html, "--sh1:") < state(&html, "--sh0:"), "and is shorter than the screen");
    assert!(svg(&html, "gl b1").contains("class=\"ad\""), "the address the page shows");
    assert!(html.contains("get('bars')"), "a link may turn them on or off");
}

#[test]
fn overlays_open_over_the_screen_where_they_say_and_close_as_the_player_closes_them() {
    let mut s = Session::new();
    let home = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 100, "name": "Home"})));
    let menu = idv(&ex(&mut s, "frame.create", json!({"x": 200, "y": 0, "width": 50, "height": 40, "name": "Menu"})));
    let detail = idv(&ex(&mut s, "frame.create", json!({"x": 400, "y": 0, "width": 100, "height": 100, "name": "Detail"})));
    let sheet = idv(&ex(&mut s, "frame.create", json!({"x": 600, "y": 0, "width": 80, "height": 20, "name": "Sheet"})));
    let layer = |s: &mut Session, parent, x, name: &str| {
        idv(&ex(s, "shape.rectangle", json!({"x": x, "y": 5, "width": 8, "height": 8, "parent": parent, "name": name})))
    };
    let open = layer(&mut s, home, 10, "Open");
    let (close, go, swap, back) =
        (layer(&mut s, menu, 2, "Close"), layer(&mut s, menu, 12, "Go"), layer(&mut s, menu, 22, "Swap"), layer(&mut s, menu, 32, "Back"));
    let add = |s: &mut Session, id, action: Value| ex(s, "proto.interaction.add", json!({"id": id, "action": action}));
    add(&mut s, open, json!({"type": "openOverlay", "dest": menu, "position": "bottomCenter", "background": "#00000080"}));
    add(&mut s, close, json!({"type": "closeOverlay"}));
    add(&mut s, go, json!({"type": "navigate", "dest": detail}));
    add(&mut s, swap, json!({"type": "swapOverlay", "dest": sheet}));
    add(&mut s, back, json!({"type": "back"}));
    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    assert!(!r["warnings"].to_string().contains("verlay"), "overlays play: {}", r["warnings"]);
    let html = html_of(&r);
    let scenario = "tap('s0', 'Open'); step(0, 'opened'); tap('s1', 'Close'); step(0, 'closed'); \
                    tap('s0', 'Open'); outside(); step(0, 'outside'); \
                    tap('s0', 'Open'); tap('s1', 'Back'); step(10, 'back'); \
                    tap('s0', 'Open'); tap('s1', 'Swap'); step(10, 'swapped'); \
                    tap('s0', 'Open'); tap('s1', 'Go'); step(10, 'went');";
    let Some(r) = play(&html, scenario) else { return };

    let opened = &r["opened"]["overlays"];
    assert_eq!(opened[0]["id"], "s1", "{r}");
    // At the bottom centre of the 100 × 100 screen, at its size, over its background.
    assert_eq!((&opened[0]["left"], &opened[0]["top"], &opened[0]["width"]), (&json!("25px"), &json!("60px"), &json!("50px")), "{r}");
    assert_eq!(opened[0]["background"], "#00000080");
    assert_eq!(r["closed"]["overlays"], json!([]), "Close overlay closes it");
    assert_eq!(r["outside"]["overlays"], json!([]), "a click outside closes it");
    assert_eq!(r["back"]["overlays"], json!([]), "Back closes the overlay");
    assert_eq!(r["back"]["visits"], json!([]), "and leaves the screen");
    let swapped = &r["swapped"]["overlays"];
    assert_eq!((swapped.as_array().map(Vec::len), &swapped[0]["id"]), (Some(1), &json!("s3")), "the sheet takes the menu's place: {r}");
    assert_eq!((&swapped[0]["left"], &swapped[0]["top"]), (&json!("10px"), &json!("80px")), "placed as the menu was: {r}");
    assert_eq!(r["went"]["hash"], "#s2", "{r}");
    assert_eq!(r["went"]["overlays"], json!([]), "going to a screen closes the overlays");
}

/// Files a page keeps beside it, named in order.
#[derive(Default)]
struct Kept(Vec<String>);

impl crate::Assets for Kept {
    fn put(&mut self, _: Vec<u8>, mime: &str) -> crate::Result<String> {
        self.0.push(mime.to_string());
        Ok(format!("f{}", self.0.len() - 1))
    }
}

#[test]
fn a_video_fill_plays_in_the_page_with_its_options_actions_and_triggers() {
    use figcraft_color::{ImageScaleMode, Paint};
    let mut s = Session::new();
    let a = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 300, "height": 400, "name": "A"})));
    ex(&mut s, "frame.create", json!({"x": 400, "y": 0, "width": 300, "height": 400, "name": "B"}));
    let video = idv(&ex(&mut s, "shape.rectangle", json!({"x": 30, "y": 40, "width": 60, "height": 80, "parent": a, "name": "Clip"})));
    let play = idv(&ex(&mut s, "shape.rectangle", json!({"x": 30, "y": 200, "width": 40, "height": 20, "parent": a, "name": "Play"})));
    let bytes = figcraft_format::video::test_clip(&[30, 220, 120]).unwrap();
    let doc = s.doc_mut().unwrap();
    let (hash, ..) = figcraft_format::add_image(doc, bytes).unwrap();
    doc.get_mut(video).unwrap().fills = vec![Paint::image(hash, ImageScaleMode::Fill)];
    ex(&mut s, "proto.videoPlayback", json!({"id": video, "autoplay": false, "loop": false}));
    let b = s.doc().unwrap().top_frames(s.page().unwrap())[1];
    ex(&mut s, "proto.interaction.add", json!({"id": play, "action": {"type": "video", "dest": video, "op": "skipForward", "secs": 2}}));
    ex(&mut s, "proto.interaction.add", json!({"id": video, "trigger": {"type": "afterVideoEnds"}, "action": {"type": "navigate", "dest": b.0}}));
    let page = s.page().unwrap();

    let mut kept = Kept::default();
    let p = crate::prototype_page_as(s.doc().unwrap(), page, crate::ProtoLayout::Fit, &mut kept, &mut crate::ScreenCache::default()).unwrap();
    assert!(p.left_out.is_empty(), "{:?}", p.left_out);
    assert!(kept.0.contains(&"video/mp4".to_string()), "the video is kept beside the page: {:?}", kept.0);
    let a_html = screen(&p.html, 0);
    let tag = &a_html[a_html.find("<video ").expect("a video element")..];
    assert!(tag.contains("id=\"v0\"") && tag.contains("data-auto=\"0\"") && !tag.contains(" loop"), "its options: {tag}");
    assert!(tag.contains("left:10%;top:10%;width:20%;height:20%;object-fit:cover"), "over its layer: {tag}");
    assert!(a_html.find("<video ").unwrap() < a_html.find("<a ").unwrap(), "under the links");
    assert!(a_html.contains("data-go=\"vid:v0:skipForward:2\""), "the action: {a_html}");
    assert!(a_html.contains("<a hidden data-vid=\"v0\" data-at=\"end\" href=\"#s1\""), "the trigger: {a_html}");
    assert!(p.html.contains("VID = {"), "the page's script plays it");

    // One self-contained file keeps the picture and says so.
    let one = crate::prototype_page(s.doc().unwrap(), page, &mut crate::Inline, &mut crate::ScreenCache::default()).unwrap();
    assert!(!one.html.contains("<video") && one.left_out.iter().any(|w| w.contains("self-contained")), "{:?}", one.left_out);
}

/// A toggle component set (`On=No` 100 × 40, `On=Yes` `wide` × 40) whose variants change to each
/// other on click, on a page of its own, and a screen on the current page with a row in auto layout
/// holding a toggle instance and a label after it. Returns the session, the toggle instance and the
/// row.
fn toggle_prototype(wide: f64) -> (Session, NodeId, NodeId) {
    let mut s = Session::new();
    let mut variants = Vec::new();
    for (k, (on, w)) in [("No", 100.0), ("Yes", wide)].into_iter().enumerate() {
        let f = idv(&ex(&mut s, "frame.create", json!({"x": k as f64 * 200.0, "y": 0, "width": w, "height": 40, "name": format!("On={on}")})));
        let fill = if k == 0 { "#cccccc" } else { "#22aa55" };
        ex(
            &mut s,
            "shape.rectangle",
            json!({"x": 0, "y": 0, "width": w, "height": 40, "parent": f, "props": {"name": "Track", "fills": [{"type": "solid", "color": fill}]}}),
        );
        variants.push(idv(&ex(&mut s, "component.create", json!({"ids": [f]}))));
    }
    let set = idv(&ex(&mut s, "component.combineVariants", json!({"ids": variants.clone()})));
    for (from, to) in [(variants[0], variants[1]), (variants[1], variants[0])] {
        ex(&mut s, "proto.interaction.add", json!({"id": from, "trigger": {"type": "onClick"}, "action": {"type": "changeTo", "dest": to}}));
    }
    let screens = idv(&ex(&mut s, "page.add", json!({"name": "Screens"})));
    ex(&mut s, "page.select", json!({"id": screens}));
    let screen = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 400, "height": 300, "name": "Settings"})));
    let row = idv(&ex(&mut s, "frame.create", json!({"x": 20, "y": 20, "width": 300, "height": 40, "parent": screen, "name": "Row"})));
    let toggle = idv(&ex(&mut s, "instance.create", json!({"component": set, "x": 0, "y": 0, "parent": row})));
    ex(&mut s, "shape.rectangle", json!({"x": 110, "y": 0, "width": 60, "height": 40, "parent": row, "props": {"name": "Label"}}));
    ex(&mut s, "layout.add", json!({"ids": [row]}));
    (s, toggle, row)
}

/// The `.ci` boxes of variant pictures in `html`: each one's holder, variant, whether it shows at
/// first, its style and what is inside it.
fn variant_boxes(html: &str) -> Vec<(String, String, bool, String, String)> {
    let mut out = Vec::new();
    for part in html.split("<div class=\"ci\" ").skip(1) {
        let head = &part[..part.find('>').unwrap()];
        let attr = |name: &str| head.split(&format!("{name}=\"")).nth(1).map(|r| r[..r.find('"').unwrap()].to_string()).unwrap_or_default();
        let body = &part[head.len() + 1..part.find("</div>").unwrap_or(part.len())];
        out.push((attr("data-h"), attr("data-k"), head.contains("data-i"), attr("style"), body.to_string()));
    }
    out
}

#[test]
fn an_instance_that_changes_variant_shows_each_variant_with_its_own_links() {
    let (s, _, _) = toggle_prototype(100.0);
    let mut kept = Kept::default();
    let doc = s.doc().unwrap().clone();
    let page = s.page().unwrap();
    let p = crate::prototype_page(&doc, page, &mut kept, &mut crate::ScreenCache::default()).unwrap();
    assert!(p.left_out.iter().all(|w| !w.contains("change to")), "change to plays: {:?}", p.left_out);
    let boxes = variant_boxes(&p.html);
    assert_eq!(boxes.len(), 2, "one picture per variant: {boxes:?}");
    let (first, second) = (&boxes[0], &boxes[1]);
    assert_eq!(first.0, second.0, "both of the same instance");
    assert!(first.2 && !second.2, "the variant it starts with shows first");
    assert!(p.html.contains(&format!("<div class=\"ci\" data-h=\"{}\" data-k=\"1\" hidden", second.0)), "the other waits hidden");
    // Same size: the pictures cover the toggle alone, at its place on the screen.
    assert_eq!(first.3, second.3);
    assert!((number_after(&first.3, "width:") - 25.0).abs() < 0.01 && number_after(&first.3, "left:") >= 5.0, "{}", first.3);
    // Each variant's click shows the other, and the screen's picture has no link of its own there.
    assert!(first.4.contains(&format!("data-go=\"st:{}:1:0\"", first.0)), "{}", first.4);
    assert!(second.4.contains(&format!("data-go=\"st:{}:0:0\"", first.0)), "{}", second.4);
    assert_eq!(p.html.matches("data-go=\"st:").count(), 2, "no other link changes it");
    assert!(p.html.contains("STA = {"), "the page carries the script");
    // Each variant is a picture of its own, besides the screen's.
    assert!(kept.0.len() >= 3, "{:?}", kept.0);

    // A variant of another width moves the label after it: the pictures cover the row.
    let (mut s, _, row) = toggle_prototype(150.0);
    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    assert!(!r["warnings"].to_string().contains("change to"), "{}", r["warnings"]);
    let html = html_of(&r);
    let boxes = variant_boxes(&html);
    assert_eq!(boxes.len(), 2, "{boxes:?}");
    let row_w = s.doc().unwrap().world_bounds(row).unwrap().width();
    let width = |style: &str| number_after(style, "width:");
    assert!((width(&boxes[0].3) - row_w / 400.0 * 100.0).abs() < 0.01, "the row's width: {}", boxes[0].3);
    assert!(width(&boxes[1].3) > width(&boxes[0].3), "the row grows with the wider variant: {boxes:?}");
    for at in ["left:", "top:"] {
        assert_eq!(number_after(&boxes[0].3, at), number_after(&boxes[1].3, at), "both at the row's place");
    }
}

#[test]
fn smart_animate_moves_the_layers_that_change_between_screens_as_sprites() {
    let mut s = Session::new();
    let a = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 200, "height": 100, "name": "A"})));
    let b = idv(&ex(&mut s, "frame.create", json!({"x": 300, "y": 0, "width": 200, "height": 100, "name": "B"})));
    let rect = |s: &mut Session, parent, x, w, name: &str| {
        idv(&ex(s, "shape.rectangle", json!({"x": x, "y": 10, "width": w, "height": 20, "parent": parent, "props": {"name": name}})))
    };
    // The card moves and grows; the title stays; the badge is only on B.
    let go = rect(&mut s, a, 10, 40, "Card");
    rect(&mut s, b, 100, 80, "Card");
    rect(&mut s, a, 150, 30, "Title");
    rect(&mut s, b, 150, 30, "Title");
    rect(&mut s, b, 10, 10, "Badge");
    ex(&mut s, "proto.interaction.add", json!({"id": go, "action": {"type": "navigate", "dest": b}, "transition": {"type": "smartAnimate"}}));
    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    assert!(!r["warnings"].to_string().contains("smart animate"), "it plays: {}", r["warnings"]);
    let html = html_of(&r);
    let t = class_of(screen(&html, 0), "t").expect("the link's transition");
    let sa = &html[html.find("const SA=").expect("the sprites") + 9..];
    let sa: Value = serde_json::Deserializer::from_str(sa).into_iter().next().unwrap().unwrap();
    let edge = &sa[format!("s0>s1>{}", &t[1..])];
    let sprites = edge["s"].as_array().unwrap_or_else(|| panic!("an entry for the link: {sa}"));
    assert_eq!(sprites.len(), 1, "only the card changes: {sprites:?}");
    let (from, to) = (&sprites[0][1], &sprites[0][3]);
    let n = |v: &Value| v.as_f64().unwrap();
    assert!(n(&to[0]) > n(&from[0]), "it moves right: {from} → {to}");
    assert!(n(&to[2]) > n(&from[2]), "and grows: {from} → {to}");
    assert!(edge["ms"].as_f64().is_some_and(|ms| ms > 0.0), "with the link's timing: {edge}");
    // The screens' pictures without the card are pictures of their own.
    for k in ["a", "b"] {
        assert!(edge[k].as_str().is_some_and(|src| !screen(&html, 0).contains(src) && !screen(&html, 1).contains(src)), "{edge}");
    }
    assert!(html.contains("SM = {"), "the page carries the script");
}

#[test]
fn smart_animate_between_variants_moves_their_layers_that_change() {
    let (mut s, toggle, _) = toggle_prototype(150.0);
    let doc = s.doc().unwrap();
    let Some(figcraft_doc::NodeKind::Instance { component, .. }) = doc.node(toggle).map(|n| n.kind.clone()) else { panic!("an instance") };
    let set = doc.node(component).and_then(|n| n.parent).unwrap();
    let vs = doc.node(set).unwrap().children.clone();
    ex(&mut s, "proto.interaction.clear", json!({"ids": vs.clone()}));
    for (from, to) in [(vs[0], vs[1]), (vs[1], vs[0])] {
        ex(&mut s, "proto.interaction.add", json!({"id": from, "action": {"type": "changeTo", "dest": to}, "transition": {"type": "smartAnimate"}}));
    }
    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    assert!(!r["warnings"].to_string().contains("smart animate"), "it plays: {}", r["warnings"]);
    let html = html_of(&r);
    assert!(html.contains(":s\""), "the links ask for it: {html}");
    let sv = &html[html.find("const SV=").expect("the sprites") + 9..];
    let sv: Value = serde_json::Deserializer::from_str(sv).into_iter().next().unwrap().unwrap();
    let sprites = sv["h0:0>1"]["s"].as_array().unwrap_or_else(|| panic!("each way: {sv}"));
    assert!(sv["h0:1>0"]["s"].is_array(), "{sv}");
    // The track grows and changes colour; the label after it moves with the row.
    assert_eq!(sprites.len(), 2, "{sprites:?}");
    assert!(sprites.iter().any(|x| x[3][2].as_f64() > x[1][2].as_f64()), "a sprite grows: {sprites:?}");
    assert!(html.contains("SM = {") && html.contains("const SA={};"), "the page carries the script");
}

#[test]
fn an_overlay_kept_inside_a_screen_opens_as_a_screen_of_its_own() {
    let mut s = Session::new();
    let home = idv(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 100, "name": "Home"})));
    let dialog = idv(&ex(&mut s, "frame.create", json!({"x": 10, "y": 10, "width": 60, "height": 40, "name": "Dialog", "parent": home})));
    ex(&mut s, "node.set", json!({"ids": [dialog], "visible": false}));
    let open = idv(&ex(&mut s, "shape.rectangle", json!({"x": 80, "y": 80, "width": 8, "height": 8, "parent": home, "name": "Open"})));
    ex(&mut s, "proto.interaction.add", json!({"id": open, "action": {"type": "openOverlay", "dest": dialog}}));
    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    assert!(!r["warnings"].to_string().contains("top-level"), "the dialog plays: {}", r["warnings"]);
    let html = html_of(&r);
    assert!(html.contains("id=\"s1\""), "the dialog is a screen of its own");
    // A link to an overlay since deleted does nothing, as in the player, and isn't reported.
    ex(&mut s, "edit.delete", json!({"ids": [dialog]}));
    let r = ex(&mut s, "file.exportPrototypeHtml", json!({}));
    assert!(!r["warnings"].to_string().contains("top-level"), "{}", r["warnings"]);
}
