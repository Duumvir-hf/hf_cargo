//! The cargo panel's reset & refresh button: clears the detach reserve and rebuilds the panel.
//!
//! ## Why a fresh element
//!
//! v0.1.9 cloned the panel's `MAPMODE_RP` label with `CopyObject`, attached the clone and renamed it.
//! The clone was never registered in `GUI_ELEMENTS` and shared the source label's media handle, so
//! the map teardown on a town transition freed that handle once per clone and the game crashed.
//! A clone is not a control; this module builds a **new** `Gui` the way the game builds its own.
//!
//! ## Construction order
//!
//! ```text
//! mem = New(0xe70); gui = GUI_DefaultConstructor(mem, 0)
//! identifier via EscadraName_AssignFromCStr 0x140015390
//! Body flags: meta 0x8000000000000, gui 1, scalable 0, shakeEnabled 0, renderlines 0, shadow 0,
//!             ambient 1.0, helpIndex 1, focusable 1, dragable 0, selectable 0, opacity 1.0
//! mesh: New(0x58); Mesh 0x14027e9e0; gui->mesh(+0x1b8) = mesh
//!       handleBodyMesh? 0x14001c300(gui, 4, half_w, half_h)     ; sets +0x218/+0x21c
//! setXposYpos 0x1400520b0(gui, GOLD's stored position + offset)
//! Gui_LoadAndInitElements 0x1401636b0(gui)        ; registers by name + recomputes the box
//! panel->vtable[+0x50](panel, gui, 0, 0)          ; Body::Add - rebases stage and position
//! setXposYpos again with GOLD's stored position    ; the attach transformed the requested one
//! gui->+0x8d8 = template's stage
//! SetBackground_(gui, 0, <art name>, -1.0, 0, -1)  ; the button animation
//! Body_UpdateHudMarkers 0x14002d7b0(gui, 1)       ; +0x910 and draw markers
//! gui->vtable[+0x88](gui)                         ; GUI::Load
//! ```
//!
//! ## Art and states
//!
//! The three animations are the element's `backname` / `backnameFocus` / `backnameUse`, the same
//! three state names the fleet-selection cards use. The engine resolves them through
//! `Gui_ResolveMediaName` on its own events (`Gui_OnHoverEnter` resolves `backnameFocus`,
//! `Gui_StartElementDrag` resolves `backnameUse`, the restore path resolves `backname`).
//! In English the names get `_eng` (the game's own suffix rule: `coreLanguage != 1`, i.e.
//! `CORE_LANGUAGE` missing or 0).
//!
//! ## How the art reaches the screen
//!
//! A body sprite of a dynamically built child is never drawn on this panel: `Gui_Draw` paints the
//! state mesh (`+0xb78`), the plain text and the rich label, and sprites go through the map's HUD
//! marker tables, which do not run for this late subtree.
//!
//! The rich label is the one proven draw path here, and it carries animations: markup text
//! containing `{animation=NAME}` is resolved by `Gui_LayoutText 0x1401636d0` into the label at
//! `+0xd08`, and `Text_ProcessAtDirectives`'s `animation` branch loads `NAME` through
//! `loadMediaByName_` and emits an inline cell of the animation's own size. `Gui_Draw` then paints
//! that label (`+0xd18 != 0`) through `Text_DrawRichLabel 0x140169420`.
//!
//! The element therefore carries `{animation=cargo_refresh_reset}` as its rich label. Hover and
//! press re-lay the label with the matching name from the engine's own resolve event - no polling.
//! The label is centred on the box horizontally and starts at its top edge, so an 80 x 54 animation
//! in an 80 x 54 box fills it exactly.
//!
//! There is no text: the label is baked into the animation.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};

use patchy::Trampoline;

use crate::mem;
use crate::reserve;
// Functions. `GUI_REGISTER` is `Gui_LoadAndInitElements`: it calls `LoadAllGuiElementsIntoGlobal`,
// which is the only function that inserts a GUI into the name list (and sets the registry cell).
const GUI_NEW: usize = 0x1_4033_4094;
const GUI_CONSTRUCTOR: usize = 0x1_4012_a910;
const GUI_FIND_ELEMENT: usize = 0x1_401a_9170;
const GUI_REGISTER: usize = 0x1_4016_36b0;
const STRING_ASSIGN: usize = 0x1_4001_5390;
const GUI_SET_POSITION: usize = 0x1_4005_20b0;
/// `SetBackground_ 0x14001be50` - appends one `Sprite` to the body's vector (`+0x8c0`).
const SET_BACKGROUND: usize = 0x1_4001_be50;
/// `Gui_LayoutText 0x1401636d0` (GUI vtable `+0x2d8`) - lays markup into the rich label at `+0xd08`.
const LAYOUT_TEXT: usize = 0x1_4016_36d0;
/// `Mesh` - constructs the body's mesh object (`New(0x58)` buffer).
const MESH_CONSTRUCTOR: usize = 0x1_4027_e9e0;
/// `handleBodyMesh_` - fills the vertex array, then calls the body's bounds recompute.
const HANDLE_BODY_MESH: usize = 0x1_4001_c300;
/// `Body_UpdateHudMarkers(body, initialise)` - with `1` it sets `+0x910` and registers the body's
/// draw markers; native GUI builders call it after the stage/flags are final.
const BODY_UPDATE_HUD_MARKERS: usize = 0x1_4002_d7b0;
/// `Body_GetInheritedStage(body, stage)` - the parent-chain stage the marker layer starts from.
const INHERITED_STAGE: usize = 0x1_4003_3b00;

const NODE_ADD_SLOT: usize = 0x50;
const GUI_LOAD_SLOT: usize = 0x88;

// Node / Body / Gui fields (Steam 1.163).
const NODE_STATE: usize = 0x48;
/// `Node.master` (`+0x80`) + `Link.target` (`+0x08`).
const BODY_MASTER_TARGET: usize = 0x88;
const BODY_POSITION_X: usize = 0x128;
const BODY_POSITION_Y: usize = 0x12c;
const BODY_HITBOX_WIDTH: usize = 0x218;
const BODY_HITBOX_HEIGHT: usize = 0x21c;
/// `Body.mesh`: the vertex holder `Body_ComputeMeshBounds` reads.
const BODY_MESH: usize = 0x1b8;
const BODY_META: usize = 0x1c0;
const BODY_LAYER: usize = 0x1f0;
const BODY_STAGE: usize = 0x8d8;
const BODY_HUD_READY: usize = 0x910;
const BODY_OPACITY: usize = 0x8f8;
const BODY_GUI: usize = 0x91c;
const BODY_SCALABLE: usize = 0x91d;
const BODY_SHAKE_ENABLED: usize = 0x91e;
const BODY_RENDERLINES: usize = 0x929;
const BODY_SHADOW: usize = 0x944;
/// `computedOpacity`, written by the render transform pass; `Gui_Draw` builds the text alpha from it.
const BODY_COMPUTED_OPACITY: usize = 0x98c;
const BODY_AMBIENT: usize = 0xa14;
const BODY_HELP_INDEX: usize = 0xa34;
const BODY_FOCUSABLE: usize = 0xa38;
const BODY_DRAGABLE: usize = 0xa39;
const BODY_SELECTABLE: usize = 0xa3c;
const GUI_IDENTIFIER: usize = 0xa40;
const GUI_IDENTIFIER_LENGTH: usize = 0xa50;
const GUI_IDENTIFIER_CAPACITY: usize = 0xa58;
const GUI_REGISTRY_CELL: usize = 0xba8;
const GUI_CLICKABLE: usize = 0xca0;
const GUI_CHECKABLE: usize = 0xca1;
const GUI_TEXTABLE: usize = 0xca2;
/// `Gui.str` (`+0xd08`) length at `+0xd18`: the laid-out rich label. `Gui_Draw` paints it while this
/// is non-zero.
const GUI_RICH_LABEL_LENGTH: usize = 0xd18;
/// `Gui.str` bytes (`+0xd08`, capacity `+0xd20`): the laid-out cell records `Text_DrawRichLabel` walks.
const GUI_RICH_LABEL: usize = 0xd08;
const GUI_RICH_LABEL_CAPACITY: usize = 0xd20;
/// The per-element vector of animation handles the `{animation=}` cell indexes into, and its ends.
const GUI_LABEL_VECTOR: usize = 0xd28;
const GUI_LABEL_VECTOR_END: usize = 0xd30;
const GUI_LABEL_VECTOR_CAPACITY: usize = 0xd38;
/// `Gui.fontBlend` (`+0xdac`): `Font_SetGlyphParam` in the draw path. `Body_ConfigureGuiShell` does
/// not write it either, so it is only a determinism problem, not a difference against vanilla.
const GUI_FONT_BLEND: usize = 0xdac;
/// `Gui.glyphCount` (`+0xd7c`): the reader's per-label quad budget is this plus one.
const GUI_GLYPH_COUNT: usize = 0xd7c;
/// `Gui.labelColour` (`+0xd84`): a glyph-only colour override; animation cells ignore it.
const GUI_LABEL_COLOUR: usize = 0xd84;
/// `Body.interactiveOpacity` (`+0xca4`): non-zero makes `Gui_Draw` fade the element by the player
/// ship's distance. Also not written by the native initializer.
const BODY_INTERACTIVE_OPACITY: usize = 0xca4;

/// The animation object (`hgeAnimation`, 0x1c8 bytes) as the cell draw reads it: colour `+0x118`,
/// texture `+0x160`, blend flags `+0x168`, extents `+0x188/+0x18c`, hotspot `+0x198/+0x19c`.
const QUAD_COLOUR: usize = 0x118;
const QUAD_TEXTURE: usize = 0x160;
const QUAD_BLEND: usize = 0x168;
const QUAD_EXTENT_X: usize = 0x188;
const QUAD_EXTENT_Y: usize = 0x18c;
const QUAD_ORIGIN_X: usize = 0x198;
const QUAD_ORIGIN_Y: usize = 0x19c;
/// The label's measured size, written by `Gui_LayoutText`.
const GUI_TEXT_WIDTH: usize = 0xd70;
const GUI_TEXT_HEIGHT: usize = 0xd74;
/// `Gui.font`: `Gui_LayoutText` resolves it through `Font_SetupByName` and lays out nothing without it.
const GUI_FONT: usize = 0xd88;
const GUI_FONT_SCALE: usize = 0xda8;
/// `Gui.align`: 0 centres the laid-out label on the element.
const GUI_ALIGN: usize = 0xdb4;
/// `Body.scale` (`m_scale.x/y`): the rich label's draw scale for a non-scalable element.
/// The `Body` constructor does not initialise it; the `m_scale` property does, so a fresh element
/// built by field writes carries whatever `New` left there.
const BODY_SCALE_X: usize = 0x920;
const BODY_SCALE_Y: usize = 0x924;
/// `Gui.text_shift`: added after the alignment; both zero puts the label on the box.
const GUI_TEXT_SHIFT_X: usize = 0xdbc;
const GUI_TEXT_SHIFT_Y: usize = 0xdc0;
/// `Body.hudMaxLayer`, written by `Body_UpdateHudMarkers` on every per-frame rebuild.
const BODY_HUD_MAX_LAYER: usize = 0x8e8;
/// `Body.frameStamp`, written by `Body_UpdateRenderTransform` once per frame it is drawn.
const BODY_FRAME_STAMP: usize = 0x958;
/// `Body.screenPos`, written by the same transform: where the body drew.
const BODY_SCREEN_X: usize = 0x95c;
const BODY_SCREEN_Y: usize = 0x960;
/// `g_pHudMarkerTable`: `g_nHudMarkerCounts[layer]` records of 0x18 bytes, body pointer at +0x8.
const HUD_MARKER_TABLE: usize = 0x1_43fa_a680;
const HUD_MARKER_COUNTS: usize = 0x1_43a5_1160;
const HUD_MARKER_RECORD: usize = 0x18;
const HUD_MARKER_OWNER: usize = 0x08;
const HUD_MARKER_CAP: usize = 40_000;
const HUD_MARKER_LAYERS: usize = 0x46;
/// The map scene's special body list (P1 draws `+0x8b8` for these): count and pointer array.
const SPECIAL_BODY_COUNT: usize = 0x1_43a5_1154;
const SPECIAL_BODY_LIST: usize = 0x1_43a5_1280;

const _: () = assert!(BODY_POSITION_X == 0x128);
const _: () = assert!(BODY_POSITION_Y == 0x12c);
const _: () = assert!(BODY_MESH == 0x1b8);
const _: () = assert!(BODY_HITBOX_WIDTH == 0x218);
const _: () = assert!(BODY_HITBOX_HEIGHT == 0x21c);
const _: () = assert!(GUI_IDENTIFIER_LENGTH == 0xa50);
const _: () = assert!(GUI_IDENTIFIER_CAPACITY == 0xa58);

/// `GUI_ELEMENTS`: a `std::list` sentinel and its count.
const GUI_ELEMENTS: usize = 0x1_43a_13ac8;
const GUI_ELEMENTS_COUNT: usize = 0x1_43a_13ad0;
/// The three state media-name fields the engine resolves on hover / press / restore.
const GUI_BACKNAME: usize = 0xab8;
const GUI_BACKNAME_FOCUS: usize = 0xad8;
const GUI_BACKNAME_USE: usize = 0xaf8;
/// `Gui_ResolveMediaName(element, name)` - the single function the engine calls with the state
/// name on hover (`backnameFocus`), press (`backnameUse`) and restore (`backname`).
pub(crate) const RESOLVE_SITE: usize = 0x1_4016_bc70;
/// `MOV [RSP+8],RBX; PUSH RDI; SUB RSP,0x20; MOV RBX,RDX`
pub(crate) const RESOLVE_STOLEN: [u8; 13] = [
    0x48, 0x89, 0x5c, 0x24, 0x08, 0x57, 0x48, 0x83, 0xec, 0x20, 0x48, 0x8b, 0xda,
];
pub(crate) const RESOLVE_CONTINUATION: usize = 0x1_4016_bc7d;
/// `coreLanguage`: 1 = Russian, 2 = English; the options button writes it live.
const CORE_LANGUAGE: usize = 0x1_403c_0e1c;
const LANGUAGE_RUSSIAN: i32 = 1;
/// `playSFXSound 0x1402e30e0` (`SX::play`): the engine's one-shot sound entry.
const PLAY_SFX: usize = 0x1_402e_30e0;
/// `[0x147fc6f88]`: the owner the native GUI sounds pass (`GlobalNode_`).
const GLOBAL_NODE: usize = 0x1_47fc_6f88;
/// The native switch sounds: `mainMap` (hover enter) and `miscLabelsIntelBadges` (leave) play the
/// on/off pair at 10.0 through channel 0xb, and `GUI_ClickFunc` plays the press at 80.0.
const SWITCH_ON: &[u8] = b"switch_on\0";
const SWITCH_OFF: &[u8] = b"switch_off\0";
const SWITCH_PRESS: &[u8] = b"switch_press\0";
/// The stock click sound played by the missile marker pick (`Map_BuildMissileMarkers`).
const BUTTON_CLICK: &[u8] = b"button_01\0";
const GUI_SFX_CHANNEL: i32 = 0x0b;
const SWITCH_ON_VOLUME: f32 = 10.0;
const SWITCH_OFF_VOLUME: f32 = 10.0;
const SWITCH_PRESS_VOLUME: f32 = 80.0;
const BUTTON_CLICK_VOLUME: f32 = 30.0;
/// `Gui_ResolveMediaName` asked for one of the three state arts; stored in [`SWITCH`].
const SWITCH_NONE: i32 = 0;
const SWITCH_HOVER: i32 = 1;
const SWITCH_PRESSED: i32 = 2;
/// Suffix the game appends to localized resource names in English (`String_AppendEngSuffix`).
const ENGLISH_SUFFIX: &str = "_eng";

/// `New(0xe70)` is the size `GUI::GUI_2` is constructed in.
const GUI_SIZE: usize = 0xe70;
/// The native `New(0x58)` mesh object `CreateShell` allocates.
const MESH_SIZE: usize = 0x58;
const MESH_SIDES: i32 = 4;
/// `1/sqrt(2)`: a 4-gon vertex offset whose bounding box is exactly the requested extent.
const MESH_VERTEX: f32 = 0.707_106_77;
/// The SSO fields of an `EscadraName`: 16 inline bytes, length at `+0x10`, capacity at `+0x18`.
const NAME_SIZE: usize = 0x20;

const SCAN_SLACK: usize = 16;
const SCAN_MIN: usize = 256;
const SCAN_MAX: usize = 4096;

const PANEL_NAME: &[u8] = b"MAPMODE_CARGO_PANEL\0";
const TEMPLATE_NAME: &[u8] = b"MAPMODE_RP\0";
/// The funds readout; the button is placed relative to its live position.
const GOLD_NAME: &[u8] = b"MAPMODE_CARGO_GOLD\0";
const CONTROL_NAME: &[u8] = b"HF_CARGO_RESET\0";

const ART_BASE: &str = "cargo_refresh_reset";
const ART_HOVER: &str = "cargo_refresh_reset_hover";
const ART_CLICK: &str = "cargo_refresh_reset_click";
/// Every state name starts with this; the resolve detour only claims names from our own set.
const ART_PREFIX: &[u8] = b"cargo_refresh_reset";
/// Longest state name the resolve detour reads; the six shipped names are 24..30 characters.
const ART_MAX: usize = 64;
/// The rich label needs a font: `Gui_LayoutText` lays out nothing when `Font_SetupByName` fails.
/// `flash_large` is the font the game's own rich-label markup uses (`Gui_BuildBuyAmmoPanel`).
const FONT_NAME: &[u8] = b"flash_large\0";
/// The animation cell is drawn at `body scale * font scale`; 1.0 keeps the 80 x 54 art its own size.
const FONT_SCALE: f32 = 1.0;

/// Horizontal offset from the GOLD readout's origin.
const GOLD_OFFSET_X: f32 = 131.0;

/// Panel-local (centre-origin) fallback position.
const CONTROL_X: f32 = -330.0;
const CONTROL_Y: f32 = -184.0;
/// The animation is 80 x 54; the hit box matches it.
const CONTROL_WIDTH: f32 = 80.0;
const CONTROL_HEIGHT: f32 = 54.0;

const SHOWN: i32 = 2;
/// `Body_ConfigureGuiShell`'s meta value plus bits 0 and 2: `Body_UpdateHudMarkers` appends a body
/// with `(meta & 5) == 5` to the map-object list the map scene renders from.
const GUI_META: u64 = 0x8_0000_0000_0005;
const DEBOUNCE_MS: u64 = 250;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Art {
    Base,
    Hover,
    Click,
}

type NewFn = unsafe extern "C" fn(usize) -> *mut u8;
type ConstructorFn = unsafe extern "C" fn(*mut u8, usize) -> *mut u8;
type MeshConstructorFn = unsafe extern "C" fn(*mut u8) -> *mut u8;
/// `handleBodyMesh_(body, sides, xDir, yDir)`. On Win64 a float uses the XMM register matching its
/// **position** (3rd -> XMM2, 4th -> XMM3), which is exactly what the native body reads.
type HandleMeshFn = unsafe extern "C" fn(*mut u8, i32, f32, f32);
type FindFn = unsafe extern "C" fn(*const u8) -> usize;
type AssignFn = unsafe extern "C" fn(*mut u8, *const u8) -> *mut u8;
type SetPositionFn = unsafe extern "C" fn(*mut u8, *const f32);
type SetBgFn = unsafe extern "C" fn(*mut u8, i32, *const u8, f32, u8, i32) -> *mut u8;
type LayoutTextFn = unsafe extern "C" fn(*mut u8, *mut u8);
type AddFn = unsafe extern "C" fn(*mut u8, *mut u8, usize, usize);
type MarkersFn = unsafe extern "C" fn(*mut u8, u8);
type InheritedStageFn = unsafe extern "C" fn(*mut u8, i32) -> i32;
type CallFn = unsafe extern "C" fn(*mut u8);

/// `playSFXSound(channel, name, owner, volume, pitch, fadeVolume, pitchScale, loop, falloffBand,
/// param10, persistent, pan, freeOnLevelLoad)`.
///
/// The float positions matter on Win64: `volume` is the fourth argument, so it travels in `XMM3`,
/// and `pitch` is the fifth, so it is on the stack, exactly as the native call sites store it.
type PlaySfxFn =
    unsafe extern "C" fn(i32, *const u8, usize, f32, f32, usize, usize, u8, i32, u8, u8, f32, u8);

static PANICKED: AtomicBool = AtomicBool::new(false);
static SCAN_WARNED: AtomicBool = AtomicBool::new(false);
static BLOCKED_WARNED: AtomicBool = AtomicBool::new(false);
/// Set when a built element failed to register. A second build would only stack another element.
static BUILD_FAILED: AtomicBool = AtomicBool::new(false);
static LAST_CLICK_MS: AtomicU64 = AtomicU64::new(0);
/// The art state the resolve detour last saw, so each switch sound plays once per transition.
static SWITCH: AtomicI32 = AtomicI32::new(SWITCH_NONE);

/// An `EscadraName` (32 bytes, 8-aligned) that `Gui_LayoutText` may free.
///
/// `Gui_LayoutText` takes ownership of the name it is given and tidies it at the end, so the native
/// callers pass a `CopyEscadraName` temporary. One reusable buffer is enough: after the layout the
/// object is empty and `EscadraName_AssignFromCStr` may fill it again.
#[repr(C, align(8))]
struct NameBuffer([u8; NAME_SIZE]);

static MARKUP: std::sync::Mutex<NameBuffer> = std::sync::Mutex::new(NameBuffer([0; NAME_SIZE]));

/// Builds or revalidates the reset button after a panel bind.
///
/// Called from `panel::on_bind`, on the game thread, after `MapMode_BindCargoPanel` has run.
pub(crate) fn ensure() {
    if BUILD_FAILED.load(Ordering::Relaxed) {
        return;
    }

    if catch_unwind(AssertUnwindSafe(|| unsafe { run() })).is_err()
        && !PANICKED.swap(true, Ordering::Relaxed)
    {
        log::error!("hf_cargo: the reset button hook panicked; the button is left alone");
    }
}

unsafe fn run() {
    let panel = find(PANEL_NAME);
    if panel == 0 || state(panel) != Some(SHOWN) {
        return;
    }

    let Some(elements) = scan() else {
        if !SCAN_WARNED.swap(true, Ordering::Relaxed) {
            log::warn!("hf_cargo: the GUI list walk was incomplete; the reset button is not built");
        }
        return;
    };

    let mut reusable = 0;
    let mut blocked = false;
    for &gui in &elements {
        if !name_is(gui, CONTROL_NAME) {
            continue;
        }
        if valid_child(gui, panel) {
            reusable = gui;
            break;
        }
        // A same-name element that is not a clean child still must not be duplicated.
        if state(gui) != Some(1) {
            blocked = true;
        }
    }

    if reusable != 0 {
        unsafe { show(reusable) };
        if crate::config::verbose() {
            log::info!("hf_cargo: reset button {}", marker_report(reusable));
            log::info!("hf_cargo: reset button {}", label_report(reusable));
        }
        return;
    }
    if blocked {
        if !BLOCKED_WARNED.swap(true, Ordering::Relaxed) {
            log::warn!(
                "hf_cargo: a HF_CARGO_RESET element exists but is not owned by the current cargo \
                 panel; not building a second one"
            );
        }
        return;
    }

    let template = find(TEMPLATE_NAME);
    if template == 0 || state(template) != Some(SHOWN) {
        return;
    }

    let _ = unsafe { build(panel, template) };
}

/// True when `element` is the reset button.
pub(crate) fn is_control(element: usize) -> bool {
    element != 0 && name_is(element, CONTROL_NAME)
}

/// The registered button element, if it is live.
fn control() -> Option<usize> {
    let element = find(CONTROL_NAME);
    is_control(element).then_some(element)
}

/// One physical click: clear the reserve and rebuild the panel.
pub(crate) fn activate() {
    if !debounced() {
        return;
    }

    let cleared = reserve::clear();
    if crate::config::verbose() {
        log::info!("hf_cargo: reset button; {cleared} queued type(s) cleared, panel refreshed");
        if let Some(element) = control() {
            log::info!("hf_cargo: reset button {}", marker_report(element));
            log::info!("hf_cargo: reset button {}", label_report(element));
        }
    }
    crate::panel::refresh_counts();
}

/// Builds the `Gui_ResolveMediaName` detour.
///
/// The engine calls this function with `backnameFocus` on hover enter, `backnameUse` on press and
/// `backname` on restore. For our element the detour re-lays the rich label with the requested
/// animation and returns `true`; every other element runs the original body.
pub(crate) fn resolve_trampoline() -> Trampoline {
    let mut code: Vec<u8> = vec![
        0x51, 0x52, // push rcx, rdx
        0x48, 0x83, 0xec, 0x28, // sub rsp, 0x28
        0x48, 0xb8, // mov rax, imm64
    ];
    code.extend((on_resolve as *const () as usize as u64).to_le_bytes());
    code.extend([
        0xff, 0xd0, // call rax
        0x48, 0x83, 0xc4, 0x28, // add rsp, 0x28
        0x84, 0xc0, // test al, al
        0x5a, 0x59, // pop rdx, rcx
    ]);
    code.extend([0x75, (RESOLVE_STOLEN.len() + 14) as u8]); // jnz handled
    code.extend(RESOLVE_STOLEN);
    code.extend([0xff, 0x25, 0, 0, 0, 0]); // jmp [rip+0]
    code.extend((RESOLVE_CONTINUATION as u64).to_le_bytes());
    code.extend([0xb0, 0x01, 0xc3]); // handled: mov al,1; ret

    let mut trampoline = Trampoline::new();
    trampoline.bytes(&code);
    trampoline
}

/// `Gui_ResolveMediaName(element, name)`.
///
/// The name is already the art name the engine wants (`backname`, `backnameFocus` or
/// `backnameUse`), so it becomes the element's rich-label animation cell.
unsafe extern "C" fn on_resolve(element: usize, name: *const u8) -> bool {
    if name.is_null() || !is_control(element) {
        return false;
    }
    let Some(art) = c_string(name, ART_MAX) else {
        return false;
    };
    if !art.starts_with(ART_PREFIX) {
        // Not one of our state names: the engine's own lookup stays in charge.
        return false;
    }

    let laid_out = catch_unwind(AssertUnwindSafe(|| unsafe {
        // The engine resolves exactly one state name per hover/press/restore event, so this is the
        // button's switch-sound event as well as its art event.
        play_switch(&art);
        layout_art(element, &art);
        log_art(element, &art);
    }));
    if laid_out.is_err() && !PANICKED.swap(true, Ordering::Relaxed) {
        log::error!("hf_cargo: laying out the reset button art panicked");
    }
    // Handled: the original lookup is skipped, so the animation never becomes the state mesh.
    true
}

/// The switch state one of our three state arts represents.
fn switch_state(art: &[u8]) -> i32 {
    if art.starts_with(ART_HOVER.as_bytes()) {
        SWITCH_HOVER
    } else if art.starts_with(ART_CLICK.as_bytes()) {
        SWITCH_PRESSED
    } else {
        SWITCH_NONE
    }
}

/// The sound, and its volume, that a transition between two switch states should play.
///
/// This mirrors the fleet-selection cards: `mainMap` plays `switch_on` when the cursor enters,
/// `miscLabelsIntelBadges` plays `switch_off` when it leaves, and `GUI_ClickFunc` plays
/// `switch_press` on a press. Releasing the button resolves the hover art again while the cursor is
/// still on it, so that transition (`pressed -> hover`) is deliberately silent.
fn switch_sound(previous: i32, state: i32) -> Option<(&'static [u8], f32)> {
    match (previous, state) {
        (SWITCH_NONE, SWITCH_HOVER) => Some((SWITCH_ON, SWITCH_ON_VOLUME)),
        (SWITCH_NONE | SWITCH_HOVER, SWITCH_PRESSED) => Some((SWITCH_PRESS, SWITCH_PRESS_VOLUME)),
        (SWITCH_HOVER | SWITCH_PRESSED, SWITCH_NONE) => Some((SWITCH_OFF, SWITCH_OFF_VOLUME)),
        _ => None,
    }
}

/// Plays the stock `button_01` click sound for a cargo row or queue badge interaction.
pub(crate) fn play_button_click() {
    let play: PlaySfxFn = unsafe { std::mem::transmute(PLAY_SFX) };
    let owner = mem::pointer(GLOBAL_NODE);
    // SAFETY: the name is a NUL-terminated static, the owner is the global the native call sites
    // pass, and the argument layout is the one `Map_BuildMissileMarkers` uses for this sound.
    unsafe {
        play(
            GUI_SFX_CHANNEL,
            BUTTON_CLICK.as_ptr(),
            owner,
            BUTTON_CLICK_VOLUME,
            1.0,
            0,
            0,
            0,
            0,
            0,
            0,
            0.0,
            0,
        )
    };
}

/// Plays the switch sound for the state `art` names, when it is a change of state.
unsafe fn play_switch(art: &[u8]) {
    let state = switch_state(art);
    let previous = SWITCH.swap(state, Ordering::Relaxed);
    let Some((name, volume)) = switch_sound(previous, state) else {
        return;
    };

    let play: PlaySfxFn = unsafe { std::mem::transmute(PLAY_SFX) };
    let owner = mem::pointer(GLOBAL_NODE);
    // SAFETY: the name is a NUL-terminated static, the owner is the global the native call sites
    // pass, and the argument layout is the one those call sites use.
    unsafe {
        play(
            GUI_SFX_CHANNEL,
            name.as_ptr(),
            owner,
            volume,
            1.0,
            0,
            0,
            0,
            0,
            0,
            0,
            0.0,
            0,
        )
    };
}

/// Re-lays the element's rich label as one `{animation=NAME}` cell.
///
/// `Gui_LayoutText` clears the label, resolves the font at `+0xd88`, appends the cell record for the
/// animation (loading it by name through `loadMediaByName_`) and takes ownership of the name it is
/// given, so the string is built in [`MARKUP`] rather than in a local.
unsafe fn layout_art(element: usize, art: &[u8]) {
    let markup = markup_for(art);
    unsafe { layout_markup(element, &markup) };
}

/// Re-lays an element's rich label from NUL-terminated markup.
///
/// # Safety
///
/// `element` must be a live `Gui` on the game thread.
pub(crate) unsafe fn layout_markup(element: usize, markup: &[u8]) {
    let mut buffer = MARKUP
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let name = buffer.0.as_mut_ptr() as usize;
    unsafe { assign(name, markup) };

    let layout: LayoutTextFn = unsafe { std::mem::transmute(LAYOUT_TEXT) };
    // SAFETY: `name` points at a live `EscadraName`; the layout owns and tidies it.
    unsafe { layout(element as *mut u8, name as *mut u8) };
}

/// The rich-label markup for one state art: a single inline animation cell, NUL-terminated.
fn markup_for(art: &[u8]) -> Vec<u8> {
    let mut markup = Vec::with_capacity(art.len() + 14);
    markup.extend_from_slice(b"{animation=");
    markup.extend_from_slice(art);
    markup.extend_from_slice(b"}\0");
    markup
}

/// Logs a state change of the drawn art once, with the label it produced.
fn log_art(element: usize, art: &[u8]) {
    static LAST: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());
    let mut last = LAST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if last.as_slice() == art {
        return;
    }
    last.clear();
    last.extend_from_slice(art);
    if crate::config::verbose() {
        log::info!(
            "hf_cargo: reset button art '{}' (label {} chars, measured {}x{})",
            String::from_utf8_lossy(art),
            rich_length(element),
            template_field::<i32>(element, GUI_TEXT_WIDTH, 0),
            template_field::<i32>(element, GUI_TEXT_HEIGHT, 0)
        );
    }
}

/// The rich label's byte length at `+0xd18`; zero means `Gui_Draw` paints no label.
fn rich_length(element: usize) -> u64 {
    if !mem::readable(element + GUI_RICH_LABEL_LENGTH, 8) {
        return 0;
    }
    // SAFETY: just proved readable for eight bytes.
    unsafe { mem::read::<u64>(element + GUI_RICH_LABEL_LENGTH) }
}

/// Reports the fields the `{animation=}` cell draw reads, plus the fields of the animation it points
/// at. Diagnostic for the invisible art: `Text_DrawRichLabel` reads `+0xd28` (handle vector), the
/// label bytes, `+0xa14` (the quad scale), `+0x920` (label scale), `+0x98c` (quad alpha) and
/// `+0x95c/+0x960` (position), and nothing else is cached between layout and draw.
fn label_report(element: usize) -> String {
    let length = rich_length(element) as usize;
    let capacity = template_field::<u64>(element, GUI_RICH_LABEL_CAPACITY, 0);
    let bytes = if capacity < 0x10 {
        element + GUI_RICH_LABEL
    } else {
        mem::pointer(element + GUI_RICH_LABEL)
    };
    let mut hex = String::new();
    for index in 0..length.min(18) {
        if !mem::readable(bytes + index, 1) {
            hex.push_str("--");
            continue;
        }
        // SAFETY: just proved readable for this byte.
        let byte = unsafe { mem::read::<u8>(bytes + index) };
        hex.push_str(&format!("{byte:02x}"));
    }

    let vector = mem::pointer(element + GUI_LABEL_VECTOR);
    let vector_end = mem::pointer(element + GUI_LABEL_VECTOR_END);
    let animated = if vector != 0 && vector_end > vector {
        mem::pointer(vector)
    } else {
        0
    };
    // At draw time the reader temporarily writes originX; the stored value is the parsed hotspot.
    let quad = if animated == 0 {
        "none".to_string()
    } else {
        format!(
            "tex {:#x} blend {:#x} extent {:.0}x{:.0} hotspot {:.0},{:.0} colour {:#010x}",
            template_field::<u64>(animated, QUAD_TEXTURE, 0),
            template_field::<u32>(animated, QUAD_BLEND, 0),
            template_field::<f32>(animated, QUAD_EXTENT_X, f32::NAN),
            template_field::<f32>(animated, QUAD_EXTENT_Y, f32::NAN),
            template_field::<f32>(animated, QUAD_ORIGIN_X, f32::NAN),
            template_field::<f32>(animated, QUAD_ORIGIN_Y, f32::NAN),
            template_field::<u32>(animated, QUAD_COLOUR, 0)
        )
    };

    format!(
        "label {length} chars cap {capacity} hex '{hex}' vector {vector:#x}..{vector_end:#x} cap \
         {:#x} entries {} animated {animated:#x} [{quad}] ambient {:.2} scale {:.2}/{:.2} \
         scalable {} fontScale {:.2} fontBlend {:#x} glyphs {} colour {:#x} computed {:.2} \
         opacity {:.2} interactiveOpacity {:.2}",
        mem::pointer(element + GUI_LABEL_VECTOR_CAPACITY),
        (vector_end.saturating_sub(vector)) / 8,
        template_field::<f32>(element, BODY_AMBIENT, f32::NAN),
        template_field::<f32>(element, BODY_SCALE_X, f32::NAN),
        template_field::<f32>(element, BODY_SCALE_Y, f32::NAN),
        template_field::<u8>(element, BODY_SCALABLE, 0),
        template_field::<f32>(element, GUI_FONT_SCALE, f32::NAN),
        template_field::<u32>(element, GUI_FONT_BLEND, 0),
        template_field::<i32>(element, GUI_GLYPH_COUNT, -1),
        template_field::<u32>(element, GUI_LABEL_COLOUR, 0),
        template_field::<f32>(element, BODY_COMPUTED_OPACITY, f32::NAN),
        template_field::<f32>(element, BODY_OPACITY, f32::NAN),
        template_field::<f32>(element, BODY_INTERACTIVE_OPACITY, f32::NAN)
    )
}

/// Reports where the element sits in the map's draw machinery (diagnostic while the art is invisible).
///
/// `Body_UpdateHudMarkers(0)` registers a type-1 whole-body marker (whose render calls `Gui_Draw`)
/// for every visible body it visits, recursing through children; the stage loop then transforms and
/// draws it. So a type-1 record for our element proves the draw pass reaches it, and its absence
/// proves the panel subtree is not visited at all.
fn marker_report(element: usize) -> String {
    let mut found = Vec::new();
    for layer in 0..HUD_MARKER_LAYERS {
        let counts = HUD_MARKER_COUNTS + layer * 4;
        if !mem::readable(counts, 4) {
            continue;
        }
        // SAFETY: just proved readable for four bytes.
        let count = (unsafe { mem::read::<u32>(counts) } as usize).min(HUD_MARKER_CAP);
        if count == 0 {
            continue;
        }
        let first = HUD_MARKER_TABLE + layer * HUD_MARKER_CAP * HUD_MARKER_RECORD;
        if !mem::readable(first, count * HUD_MARKER_RECORD) {
            continue;
        }
        for index in 0..count {
            let entry = first + index * HUD_MARKER_RECORD;
            // SAFETY: the whole record range was just proved readable.
            if unsafe { mem::read::<usize>(entry + HUD_MARKER_OWNER) } != element {
                continue;
            }
            // SAFETY: same.
            let kind = unsafe { mem::read::<i32>(entry) };
            found.push(format!("{layer:#x}:{kind}"));
        }
    }

    let special = special_body(element);
    let stamp = template_field::<i32>(element, BODY_FRAME_STAMP, 0);
    let x = template_field::<f32>(element, BODY_SCREEN_X, f32::NAN);
    let y = template_field::<f32>(element, BODY_SCREEN_Y, f32::NAN);
    let max_layer = template_field::<i32>(element, BODY_HUD_MAX_LAYER, -1);
    let opacity = template_field::<f32>(element, BODY_OPACITY, 0.0);
    let computed = template_field::<f32>(element, BODY_COMPUTED_OPACITY, 0.0);
    let ready = template_field::<u8>(element, BODY_HUD_READY, 0);

    // A vanilla sibling of ours in the same late panel: does the subtree get markers at all?
    let gold = find(GOLD_NAME);
    let gold = if gold == 0 {
        "absent".to_string()
    } else {
        format!(
            "frameStamp {} hudReady {} hudMaxLayer {}",
            template_field::<i32>(gold, BODY_FRAME_STAMP, 0),
            template_field::<u8>(gold, BODY_HUD_READY, 0),
            template_field::<i32>(gold, BODY_HUD_MAX_LAYER, -1)
        )
    };
    let layer_total = if max_layer >= 0 && (max_layer as usize) < HUD_MARKER_LAYERS {
        let counts = HUD_MARKER_COUNTS + max_layer as usize * 4;
        if mem::readable(counts, 4) {
            // SAFETY: just proved readable for four bytes.
            unsafe { mem::read::<u32>(counts) }
        } else {
            0
        }
    } else {
        0
    };

    format!(
        "markers [{}] special {special} hudReady {ready} hudMaxLayer {max_layer} frameStamp \
         {stamp} screenPos ({x:.0}, {y:.0}) opacity {opacity:.2} computed {computed:.2} \
         layerTotal {layer_total} gold {gold}",
        found.join(", ")
    )
}

/// True when the map scene's special body list holds `element`.
fn special_body(element: usize) -> bool {
    if !mem::readable(SPECIAL_BODY_COUNT, 4) {
        return false;
    }
    // SAFETY: just proved readable for four bytes.
    let count = unsafe { mem::read::<u32>(SPECIAL_BODY_COUNT) } as usize;
    let count = count.min(1000);
    if count == 0 || !mem::readable(SPECIAL_BODY_LIST, count * 8) {
        return false;
    }
    (0..count).any(|index| {
        // SAFETY: the whole pointer array was just proved readable.
        (unsafe { mem::read::<usize>(SPECIAL_BODY_LIST + index * 8) }) == element
    })
}

/// Reads a NUL-terminated C string of at most `limit` bytes, without the terminator.
fn c_string(address: *const u8, limit: usize) -> Option<Vec<u8>> {
    let address = address as usize;
    if address == 0 {
        return None;
    }
    for length in 0..limit {
        if !mem::readable(address + length, 1) {
            return None;
        }
        // SAFETY: just proved readable for this byte.
        if unsafe { mem::read::<u8>(address + length) } == 0 {
            // SAFETY: the same proved range.
            let bytes = unsafe { std::slice::from_raw_parts(address as *const u8, length) };
            return Some(bytes.to_vec());
        }
    }
    None
}

/// The animation name for `state`, with the game's English suffix when the language is not Russian.
fn art_name(state: Art) -> Vec<u8> {
    let base = match state {
        Art::Base => ART_BASE,
        Art::Hover => ART_HOVER,
        Art::Click => ART_CLICK,
    };
    let mut name = String::from(base);
    if !is_russian() {
        name.push_str(ENGLISH_SUFFIX);
    }
    let mut bytes = name.into_bytes();
    bytes.push(0);
    bytes
}

fn is_russian() -> bool {
    mem::readable(CORE_LANGUAGE, 4)
        && unsafe { mem::read::<i32>(CORE_LANGUAGE) } == LANGUAGE_RUSSIAN
}

fn debounced() -> bool {
    let now = now_ms();
    let last = LAST_CLICK_MS.load(Ordering::Relaxed);
    if now.wrapping_sub(last) < DEBOUNCE_MS {
        return false;
    }
    LAST_CLICK_MS.store(now, Ordering::Relaxed);
    true
}

fn now_ms() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

unsafe fn build(panel: usize, template: usize) -> Option<usize> {
    // A fresh element starts at rest; `GUI::Load` below resolves the base art and must not sound.
    SWITCH.store(SWITCH_NONE, Ordering::Relaxed);

    let new: NewFn = unsafe { std::mem::transmute(GUI_NEW) };
    let constructor: ConstructorFn = unsafe { std::mem::transmute(GUI_CONSTRUCTOR) };
    let raw = unsafe { new(GUI_SIZE) };
    if raw.is_null() {
        return None;
    }
    let gui = unsafe { constructor(raw, 0) } as usize;
    if gui == 0 || !mem::readable(gui, GUI_SIZE) {
        return None;
    }

    // The identifier must exist before registration; the label is baked into the animation.
    unsafe { assign(gui + GUI_IDENTIFIER, CONTROL_NAME) };
    unsafe { write_shell_flags(gui) };

    unsafe { build_mesh(gui, CONTROL_WIDTH, CONTROL_HEIGHT) };

    let gold = gold_position();
    let position = gold
        .map(|gold| [gold[0] + GOLD_OFFSET_X, gold[1]])
        .unwrap_or([CONTROL_X, CONTROL_Y]);
    let set_position: SetPositionFn = unsafe { std::mem::transmute(GUI_SET_POSITION) };
    unsafe { set_position(gui as *mut u8, position.as_ptr()) };

    // The native initializer order is configure (CreateShell -> registration) and then attach.
    // `Gui_LoadAndInitElements` is the registration step: `LoadAllGuiElementsIntoGlobal` inserts by
    // name, and it recomputes the hit box from the mesh just built.
    let register: CallFn = unsafe { std::mem::transmute(GUI_REGISTER) };
    // `New` is `malloc`, not zeroed, and registration refuses an element whose registry cell is
    // non-zero. A block reused after a freed panel carries the old element's cell, so clear it.
    unsafe { mem::write::<usize>(gui + GUI_REGISTRY_CELL, 0) };
    unsafe { register(gui as *mut u8) };

    // Registration recomputes the box from the mesh. Write the intended box again so a mesh miss
    // cannot leave a 0 x 0 control; nothing later in this build recomputes it.
    unsafe {
        mem::write::<f32>(gui + BODY_HITBOX_WIDTH, CONTROL_WIDTH);
        mem::write::<f32>(gui + BODY_HITBOX_HEIGHT, CONTROL_HEIGHT);
    }

    // Attach to the panel, not the global root: the panel owns it and sets the draw layer.
    // `Body::Add` rebases the child stage by the parent's inherited stage, and also transforms the
    // position, so the template's stage and the final position belong after the attach.
    let vtable = unsafe { mem::read::<usize>(gui) };
    let add: AddFn = unsafe { std::mem::transmute(mem::pointer(vtable + NODE_ADD_SLOT)) };
    unsafe { add(panel as *mut u8, gui as *mut u8, 0, 0) };

    if let Some(gold) = gold {
        let final_position = [gold[0] + GOLD_OFFSET_X, gold[1]];
        unsafe { set_position(gui as *mut u8, final_position.as_ptr()) };
    }

    unsafe {
        mem::write::<i32>(
            gui + BODY_STAGE,
            template_field::<i32>(template, BODY_STAGE, 0),
        );
        mem::write::<i32>(
            gui + BODY_LAYER,
            template_field::<i32>(template, BODY_LAYER, 0),
        );
        mem::write::<i32>(gui + NODE_STATE, SHOWN);
        mem::write::<u8>(gui + GUI_CLICKABLE, 1);
        mem::write::<u8>(gui + GUI_CHECKABLE, 0);
        mem::write::<u8>(gui + GUI_TEXTABLE, 0);
        mem::write::<u8>(gui + BODY_FOCUSABLE, 1);
    }

    // The engine's own three-state names: it resolves `backnameFocus` on hover enter,
    // `backnameUse` on press and `backname` on restore. The resolve detour re-lays the rich label.
    let base = art_name(Art::Base);
    let hover = art_name(Art::Hover);
    let click = art_name(Art::Click);
    unsafe {
        assign(gui + GUI_BACKNAME, &base);
        assign(gui + GUI_BACKNAME_FOCUS, &hover);
        assign(gui + GUI_BACKNAME_USE, &click);
        // One sprite; kept as the element's own art even though this panel draws no body sprites.
        set_background(gui, 0, &base);

        // The rich label's font and geometry. Without a resolvable font `Gui_LayoutText` lays out
        // nothing and `Gui_Draw` skips the label. `GUI::Load` resolves `backname` below, and that
        // resolve lays the label out, so the font has to be in place first.
        assign(gui + GUI_FONT, FONT_NAME);
        mem::write::<f32>(gui + GUI_FONT_SCALE, FONT_SCALE);
        mem::write::<i32>(gui + GUI_ALIGN, 0);
        mem::write::<f32>(gui + GUI_TEXT_SHIFT_X, 0.0);
        mem::write::<f32>(gui + GUI_TEXT_SHIFT_Y, 0.0);
    }

    // The panel was built after the map's HUD-initialisation pass, so its subtree never got the
    // `+0x910` ready byte and the per-frame marker rebuild stops at the panel. Mark the panel ready
    // (the button is the only child that needs it; the unready siblings stay skipped) so the pass
    // recurses into our element and registers its sprite.
    unsafe { mem::write::<u8>(panel + BODY_HUD_READY, 1) };

    // Registers the element's draw markers and sets the `+0x910` ready byte. The stage is final by
    // now, so the marker layer matches the panel's own children.
    let markers: MarkersFn = unsafe { std::mem::transmute(BODY_UPDATE_HUD_MARKERS) };
    unsafe { markers(gui as *mut u8, 1) };

    if find(CONTROL_NAME) != gui {
        log::error!(
            "hf_cargo: the reset button was built but not registered; hiding it instead of \
             stacking copies"
        );
        unsafe { mem::write::<i32>(gui + NODE_STATE, 0) };
        BUILD_FAILED.store(true, Ordering::Relaxed);
        return None;
    }

    let load: CallFn = unsafe { std::mem::transmute(mem::pointer(vtable + GUI_LOAD_SLOT)) };
    unsafe { load(gui as *mut u8) };

    // The rich label itself; `GUI::Load` above already resolved `backname` and laid it out, but the
    // layout is cheap and this makes the initial state explicit.
    unsafe { layout_art(gui, &base[..base.len() - 1]) };
    if rich_length(gui) == 0 {
        log::error!(
            "hf_cargo: the reset button's rich label came out empty; the art will not draw \
             (font '{}')",
            String::from_utf8_lossy(&FONT_NAME[..FONT_NAME.len() - 1])
        );
    }

    let width = template_field::<f32>(gui, BODY_HITBOX_WIDTH, 0.0);
    let height = template_field::<f32>(gui, BODY_HITBOX_HEIGHT, 0.0);
    let hud_ready = template_field::<u8>(gui, BODY_HUD_READY, 0);
    let mesh = mem::pointer(gui + BODY_MESH);
    let mesh_vertices = if mesh == 0 {
        -1
    } else {
        template_field::<i32>(mesh, 0x50, -1)
    };
    let computed = template_field::<f32>(gui, BODY_COMPUTED_OPACITY, 0.0);
    let stored_x = template_field::<f32>(gui, BODY_POSITION_X, 0.0);
    let stored_y = template_field::<f32>(gui, BODY_POSITION_Y, 0.0);
    let sprites_begin = mem::pointer(gui + 0x8c0);
    let sprites_end = mem::pointer(gui + 0x8c8);
    let sprite_count = if sprites_end > sprites_begin {
        (sprites_end - sprites_begin) / 8
    } else {
        0
    };
    let sprite = if sprite_count > 0 {
        mem::pointer(sprites_begin)
    } else {
        0
    };
    let sprite_anim = if sprite != 0 {
        mem::pointer(sprite + 0x78)
    } else {
        0
    };
    let sprite_fields = if sprite != 0 {
        format!(
            "gate {:#x} marker {} a {:.1}/{:.1}/{:.1}/{:.1} pos {:.1},{:.1} layer {}",
            template_field::<u32>(sprite, 0x128, 0),
            template_field::<i32>(sprite, 0x114, -99),
            template_field::<f32>(sprite, 0x118, 0.0),
            template_field::<f32>(sprite, 0x11c, 0.0),
            template_field::<f32>(sprite, 0x120, 0.0),
            template_field::<f32>(sprite, 0x124, 0.0),
            template_field::<f32>(sprite, 0x58, 0.0),
            template_field::<f32>(sprite, 0x5c, 0.0),
            template_field::<i32>(sprite, 0x50, -99),
        )
    } else {
        "no sprite".to_string()
    };
    let gold_text = gold
        .map(|gold| format!("({:.0}, {:.0})", gold[0], gold[1]))
        .unwrap_or_else(|| "absent".to_string());
    let panel_ready = template_field::<u8>(panel, BODY_HUD_READY, 0);
    let panel_stage = template_field::<i32>(panel, BODY_STAGE, 0);
    let panel_sprites_begin = mem::pointer(panel + 0x8c0);
    let panel_sprites_end = mem::pointer(panel + 0x8c8);
    let panel_sprites = if panel_sprites_end > panel_sprites_begin {
        (panel_sprites_end - panel_sprites_begin) / 8
    } else {
        0
    };
    let panel_media = mem::pointer(panel + 0xb78);
    let inherited_stage: InheritedStageFn = unsafe { std::mem::transmute(INHERITED_STAGE) };
    let inherited = unsafe { inherited_stage(panel as *mut u8, 0) };
    let own_stage = template_field::<i32>(gui, BODY_STAGE, 0);
    let gold_ready = gold
        .and_then(|_| {
            let gold_gui = find(GOLD_NAME);
            (gold_gui != 0).then(|| template_field::<u8>(gold_gui, BODY_HUD_READY, 0))
        })
        .unwrap_or(0);
    if crate::config::verbose() {
        log::info!(
            "hf_cargo: reset button built at requested ({}, {}) stored ({stored_x:.0}, \
             {stored_y:.0}) gold {gold_text} size {width:.0}x{height:.0} hudReady {hud_ready} mesh \
             verts {mesh_vertices} computed {computed:.2} sprites {sprite_count} anim \
             {sprite_anim:#x} {sprite_fields} stage {own_stage} panelStage {panel_stage} inherited \
             {inherited} panelReady {panel_ready} panelSprites {panel_sprites} panelMedia \
             {panel_media:#x} goldReady {gold_ready} art '{}' align {} fontScale {:.2} label {} \
             chars {}x{}",
            position[0],
            position[1],
            String::from_utf8_lossy(&base[..base.len() - 1]),
            template_field::<i32>(gui, GUI_ALIGN, 0),
            template_field::<f32>(gui, GUI_FONT_SCALE, 0.0),
            rich_length(gui),
            template_field::<i32>(gui, GUI_TEXT_WIDTH, 0),
            template_field::<i32>(gui, GUI_TEXT_HEIGHT, 0)
        );
        log::info!("hf_cargo: reset button {}", marker_report(gui));
        log::info!("hf_cargo: reset button {}", label_report(gui));
    }
    Some(gui)
}

/// Creates the body's mesh and fills it with a 4-gon whose bounding box is the requested size.
///
/// `handleBodyMesh_` calls the body's `Body_ComputeMeshBounds` (`vtable +0x1f8`) when it finishes,
/// so the hit box and centre are written from the mesh. Without this the registration path zeroes
/// them and `Gui_Draw` sees `size.x == 0`.
unsafe fn build_mesh(gui: usize, width: f32, height: f32) {
    let new: NewFn = unsafe { std::mem::transmute(GUI_NEW) };
    let constructor: MeshConstructorFn = unsafe { std::mem::transmute(MESH_CONSTRUCTOR) };
    let raw = unsafe { new(MESH_SIZE) };
    if raw.is_null() {
        return;
    }
    let mesh = unsafe { constructor(raw) };
    if mesh.is_null() {
        return;
    }
    unsafe { mem::write::<usize>(gui + BODY_MESH, mesh as usize) };

    let handle: HandleMeshFn = unsafe { std::mem::transmute(HANDLE_BODY_MESH) };
    // Position 3 -> XMM2 (xDir), position 4 -> XMM3 (yDir).
    unsafe {
        handle(
            gui as *mut u8,
            MESH_SIDES,
            width * MESH_VERTEX,
            height * MESH_VERTEX,
        )
    };
}

unsafe fn write_shell_flags(gui: usize) {
    unsafe {
        mem::write::<u64>(gui + BODY_META, GUI_META);
        mem::write::<u8>(gui + BODY_GUI, 1);
        mem::write::<u8>(gui + BODY_SCALABLE, 0);
        mem::write::<u8>(gui + BODY_SHAKE_ENABLED, 0);
        mem::write::<u8>(gui + BODY_RENDERLINES, 0);
        mem::write::<f32>(gui + BODY_SHADOW, 0.0);
        mem::write::<f32>(gui + BODY_AMBIENT, 1.0);
        mem::write::<f32>(gui + BODY_OPACITY, 1.0);
        mem::write::<f32>(gui + BODY_COMPUTED_OPACITY, 1.0);
        mem::write::<i32>(gui + BODY_HELP_INDEX, 1);
        mem::write::<u8>(gui + BODY_FOCUSABLE, 1);
        mem::write::<u8>(gui + BODY_DRAGABLE, 0);
        mem::write::<u8>(gui + BODY_SELECTABLE, 0);
        // `Text_DrawRichLabel` multiplies a non-scalable element's label by `scale.x`; the body
        // constructor leaves both scale fields to the `m_scale` property, which a fresh element
        // never receives. Whatever `New` left there (usually 0) makes the label zero-sized.
        mem::write::<f32>(gui + BODY_SCALE_X, 1.0);
        mem::write::<f32>(gui + BODY_SCALE_Y, 1.0);
        // The draw path hands these three to the font/render setters, and the native initialiser
        // does not write them either. A soft blend and no colour override are the native defaults;
        // writing them keeps a fresh element deterministic.
        mem::write::<u32>(gui + GUI_FONT_BLEND, 2);
        mem::write::<u32>(gui + GUI_LABEL_COLOUR, 0);
        mem::write::<f32>(gui + BODY_INTERACTIVE_OPACITY, 0.0);
    }
}

/// Reads a scalar from the template, or `fallback` when it is not readable.
fn template_field<T: Copy>(template: usize, offset: usize, fallback: T) -> T {
    if !mem::readable(template + offset, std::mem::size_of::<T>()) {
        return fallback;
    }
    // SAFETY: the field was just proved readable.
    unsafe { mem::read::<T>(template + offset) }
}

unsafe fn assign(destination: usize, text: &[u8]) {
    let assign: AssignFn = unsafe { std::mem::transmute(STRING_ASSIGN) };
    unsafe { assign(destination as *mut u8, text.as_ptr()) };
}

/// Appends one sprite. `-1.0` is the native "default scale" sentinel; the last two arguments are
/// `asFileName = 0` and `insert = -1`.
unsafe fn set_background(gui: usize, marker: i32, name: &[u8]) {
    let set: SetBgFn = unsafe { std::mem::transmute(SET_BACKGROUND) };
    unsafe { set(gui as *mut u8, marker, name.as_ptr(), -1.0, 0, -1) };
}

fn find(name: &[u8]) -> usize {
    let find: FindFn = unsafe { std::mem::transmute(GUI_FIND_ELEMENT) };
    // SAFETY: the name is a NUL-terminated constant and the game's own lookup is safe to call.
    unsafe { find(name.as_ptr()) }
}

unsafe fn show(gui: usize) {
    // A reused element keeps the art state of the last panel; start the switch sounds from quiet so
    // re-showing the button cannot fire a stray `switch_off`.
    SWITCH.store(SWITCH_NONE, Ordering::Relaxed);
    if state(gui) != Some(SHOWN) {
        unsafe { mem::write::<i32>(gui + NODE_STATE, SHOWN) };
    }
    // The label lives in the element, but a teardown may have emptied it; art cannot be redrawn
    // without it, so lay it out again on the state this build starts in.
    if rich_length(gui) == 0 {
        let base = art_name(Art::Base);
        unsafe { layout_art(gui, &base[..base.len() - 1]) };
    }
}

/// `+0x48`, or `None` when the object is not readable.
fn state(gui: usize) -> Option<i32> {
    if gui == 0 || !mem::readable(gui + NODE_STATE, 4) {
        return None;
    }
    // SAFETY: just proved readable.
    Some(unsafe { mem::read::<i32>(gui + NODE_STATE) })
}

/// True when `gui` is a live, registered child of `panel` that may be reused or shown.
fn valid_child(gui: usize, panel: usize) -> bool {
    match state(gui) {
        Some(0) | Some(SHOWN) => {}
        _ => return false,
    }
    if mem::pointer(gui + GUI_REGISTRY_CELL) == 0 {
        return false;
    }
    mem::pointer(gui + BODY_MASTER_TARGET) == panel
}

/// Builds one fresh native `Gui` child of the panel, the way this build's reset button is built.
///
/// The label is laid out from `markup` after `GUI::Load`; the mesh and hit box are the requested
/// size, so the caller sizes the control rather than the art (an `{animation=}` cell is not scaled
/// by the element, only positioned by it). `font` is a NUL-terminated name and `scale` multiplies
/// the rich label for a non-scalable element (`+0x920`), which is how a text-only element is shrunk.
///
/// # Safety
///
/// Called on the game thread with a live `panel`, and `template` a shown child of it whose stage and
/// layer the new element copies.
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn build_element(
    panel: usize,
    template: usize,
    name: &[u8],
    markup: &[u8],
    width: f32,
    height: f32,
    focusable: bool,
    position: (f32, f32),
    font: &[u8],
    scale: f32,
) -> Option<usize> {
    let new: NewFn = unsafe { std::mem::transmute(GUI_NEW) };
    let constructor: ConstructorFn = unsafe { std::mem::transmute(GUI_CONSTRUCTOR) };
    let raw = unsafe { new(GUI_SIZE) };
    if raw.is_null() {
        return None;
    }
    let gui = unsafe { constructor(raw, 0) } as usize;
    if gui == 0 || !mem::readable(gui, GUI_SIZE) {
        return None;
    }

    unsafe { assign(gui + GUI_IDENTIFIER, name) };
    unsafe { write_shell_flags(gui) };
    unsafe {
        mem::write::<f32>(gui + BODY_SCALE_X, scale);
        mem::write::<f32>(gui + BODY_SCALE_Y, scale);
    }
    unsafe { build_mesh(gui, width, height) };

    let set_position: SetPositionFn = unsafe { std::mem::transmute(GUI_SET_POSITION) };
    let requested = [position.0, position.1];
    unsafe { set_position(gui as *mut u8, requested.as_ptr()) };

    // Registration recomputes the box from the mesh; the requested box is written again after it.
    let register: CallFn = unsafe { std::mem::transmute(GUI_REGISTER) };
    // `New` is `malloc`, not zeroed, and registration refuses an element whose registry cell is
    // non-zero. A block reused after a freed panel carries the old element's cell, so clear it.
    unsafe { mem::write::<usize>(gui + GUI_REGISTRY_CELL, 0) };
    unsafe { register(gui as *mut u8) };
    unsafe {
        mem::write::<f32>(gui + BODY_HITBOX_WIDTH, width);
        mem::write::<f32>(gui + BODY_HITBOX_HEIGHT, height);
    }

    // Attach to the panel, not the global root: the panel owns the child and sets its draw layer.
    // `Body::Add` rebases the stage and transforms the position, so the requested stage and the
    // final position belong after the attach.
    let vtable = unsafe { mem::read::<usize>(gui) };
    let add: AddFn = unsafe { std::mem::transmute(mem::pointer(vtable + NODE_ADD_SLOT)) };
    unsafe { add(panel as *mut u8, gui as *mut u8, 0, 0) };

    unsafe {
        set_position(gui as *mut u8, requested.as_ptr());
        mem::write::<i32>(
            gui + BODY_STAGE,
            template_field::<i32>(template, BODY_STAGE, 0),
        );
        mem::write::<i32>(
            gui + BODY_LAYER,
            template_field::<i32>(template, BODY_LAYER, 0),
        );
        mem::write::<i32>(gui + NODE_STATE, SHOWN);
        mem::write::<u8>(gui + GUI_CLICKABLE, 1);
        mem::write::<u8>(gui + GUI_CHECKABLE, 0);
        mem::write::<u8>(gui + GUI_TEXTABLE, 0);
        mem::write::<u8>(gui + BODY_FOCUSABLE, u8::from(focusable));

        // The rich label's font and geometry. Without a resolvable font `Gui_LayoutText` lays out
        // nothing and `Gui_Draw` skips the label.
        assign(gui + GUI_FONT, font);
        mem::write::<f32>(gui + GUI_FONT_SCALE, FONT_SCALE);
        mem::write::<i32>(gui + GUI_ALIGN, 0);
        mem::write::<f32>(gui + GUI_TEXT_SHIFT_X, 0.0);
        mem::write::<f32>(gui + GUI_TEXT_SHIFT_Y, 0.0);
    }

    // The panel was built after the map's HUD-initialisation pass, so its subtree never got the
    // `+0x910` ready byte and the per-frame marker rebuild stops at the panel.
    unsafe { mem::write::<u8>(panel + BODY_HUD_READY, 1) };

    let markers: MarkersFn = unsafe { std::mem::transmute(BODY_UPDATE_HUD_MARKERS) };
    unsafe { markers(gui as *mut u8, 1) };

    if find(name) != gui {
        log::error!(
            "hf_cargo: a panel element was built but not registered; hiding it instead of \
             stacking copies"
        );
        unsafe { mem::write::<i32>(gui + NODE_STATE, 0) };
        return None;
    }

    let load: CallFn = unsafe { std::mem::transmute(mem::pointer(vtable + GUI_LOAD_SLOT)) };
    unsafe { load(gui as *mut u8) };

    unsafe { layout_markup(gui, markup) };
    Some(gui)
}

/// The registered element with this NUL-terminated identifier, or `0`.
pub(crate) fn element_named(name: &[u8]) -> usize {
    find(name)
}

/// Compares an element's identifier to a NUL-terminated name.
pub(crate) fn name_is_element(gui: usize, name: &[u8]) -> bool {
    name_is(gui, name)
}

/// `+0x48`, or `None` when the object is not readable.
pub(crate) fn element_state(gui: usize) -> Option<i32> {
    state(gui)
}

/// True when `gui` is a live, registered child of `panel`.
pub(crate) fn is_child_of(gui: usize, panel: usize) -> bool {
    valid_child(gui, panel)
}

/// The complete walk of `GUI_ELEMENTS`, including hidden elements, or `None` when incomplete.
pub(crate) fn all_elements() -> Option<Vec<usize>> {
    scan()
}

/// Shows a live child (`+0x48 = 2`).
pub(crate) fn show_element(gui: usize) {
    if state(gui) != Some(SHOWN) {
        unsafe { mem::write::<i32>(gui + NODE_STATE, SHOWN) };
    }
}

/// Hides a live child without freeing it (`+0x48 = 0`). The per-frame marker pass skips it, so it
/// stops drawing.
pub(crate) fn hide_element(gui: usize) {
    if state(gui) != Some(0) {
        unsafe { mem::write::<i32>(gui + NODE_STATE, 0) };
    }
}

/// Moves a live child; the stored position is panel-local and centre-origin.
pub(crate) fn place_element(gui: usize, x: f32, y: f32) {
    let position = [x, y];
    let set_position: SetPositionFn = unsafe { std::mem::transmute(GUI_SET_POSITION) };
    // SAFETY: the caller passes an element this build created and attached to the panel.
    unsafe { set_position(gui as *mut u8, position.as_ptr()) };
}

/// The live reset button's stored position and hit box `(x, y, width, height)`.
pub(crate) fn control_geometry() -> Option<(f32, f32, f32, f32)> {
    let element = control()?;
    let x = template_field::<f32>(element, BODY_POSITION_X, f32::NAN);
    let y = template_field::<f32>(element, BODY_POSITION_Y, f32::NAN);
    let width = template_field::<f32>(element, BODY_HITBOX_WIDTH, f32::NAN);
    let height = template_field::<f32>(element, BODY_HITBOX_HEIGHT, f32::NAN);
    if [x, y, width, height].iter().all(|value| value.is_finite()) {
        Some((x, y, width, height))
    } else {
        None
    }
}

/// The complete walk of `GUI_ELEMENTS`, including hidden elements, or `None` when incomplete.
fn scan() -> Option<Vec<usize>> {
    let head = mem::pointer(GUI_ELEMENTS);
    if head == 0 || !mem::readable(head, 0x18) {
        return None;
    }

    let count = if mem::readable(GUI_ELEMENTS_COUNT, 8) {
        // SAFETY: just proved readable.
        unsafe { mem::read::<u64>(GUI_ELEMENTS_COUNT) }
    } else {
        0
    };
    let limit = (count as usize)
        .saturating_add(SCAN_SLACK)
        .clamp(SCAN_MIN, SCAN_MAX);

    let mut elements = Vec::new();
    let mut node = mem::pointer(head);
    for _ in 0..limit {
        if node == head {
            return Some(elements);
        }
        if !mem::readable(node, 0x18) {
            return None;
        }
        let gui = mem::pointer(node + 0x10);
        if gui == 0 || !mem::readable(gui, 8) {
            return None;
        }
        elements.push(gui);
        node = mem::pointer(node);
    }

    None
}

/// Compares an element's identifier to a NUL-terminated constant without allocating.
///
/// `Gui_ResolveMediaName` runs for every element on every draw, so this is the hot path of the
/// detour and must stay a length check plus one bounded byte comparison.
fn name_is(gui: usize, name: &[u8]) -> bool {
    let address = gui + GUI_IDENTIFIER;
    if gui == 0 || !mem::readable(address, NAME_SIZE) {
        return false;
    }

    let expected = name.len() - 1;
    // SAFETY: the string header was just proved readable.
    let length = unsafe { mem::read::<u64>(address + 0x10) } as usize;
    if length != expected {
        return false;
    }
    // SAFETY: same.
    let capacity = unsafe { mem::read::<u64>(address + 0x18) } as usize;
    let buffer = if capacity < 16 {
        address
    } else {
        mem::pointer(address)
    };
    if buffer == 0 || !mem::readable(buffer, length) {
        return false;
    }

    // SAFETY: the bytes were just proved readable for `length`.
    let bytes = unsafe { std::slice::from_raw_parts(buffer as *const u8, length) };
    bytes == &name[..expected]
}

/// The live GOLD readout's stored (parent-local) position, from a complete GUI list walk.
fn gold_position() -> Option<[f32; 2]> {
    let elements = scan()?;
    for gui in elements {
        if !name_is(gui, GOLD_NAME) || !matches!(state(gui), Some(0) | Some(SHOWN)) {
            continue;
        }
        let x = template_field::<f32>(gui, BODY_POSITION_X, f32::NAN);
        let y = template_field::<f32>(gui, BODY_POSITION_Y, f32::NAN);
        if x.is_finite() && y.is_finite() {
            return Some([x, y]);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gui_layout_is_the_1163_one() {
        assert_eq!(GUI_SIZE, 0xe70);
        assert_eq!(GUI_IDENTIFIER, 0xa40);
        assert_eq!(GUI_IDENTIFIER_LENGTH, 0xa50);
        assert_eq!(GUI_IDENTIFIER_CAPACITY, 0xa58);
        assert_eq!(GUI_REGISTRY_CELL, 0xba8);
        assert_eq!(BODY_STAGE, 0x8d8);
        assert_eq!(BODY_MASTER_TARGET, 0x88);
        assert_eq!(BODY_POSITION_X, 0x128);
        assert_eq!(BODY_POSITION_Y, 0x12c);
        assert_eq!(BODY_HITBOX_WIDTH, 0x218);
        assert_eq!(BODY_HITBOX_HEIGHT, 0x21c);
    }

    #[test]
    fn the_rich_label_fields_are_the_1163_gui_ones() {
        // `Gui_Draw` gates on `+0xd18`, `Gui_LayoutText` reads the font at `+0xd88` and the scale at
        // `+0xda8`, and the alignment/shift are the `Gui` fields the game's own labels use.
        assert_eq!(GUI_RICH_LABEL_LENGTH, 0xd18);
        assert_eq!(GUI_FONT, 0xd88);
        assert_eq!(GUI_FONT_SCALE, 0xda8);
        assert_eq!(GUI_ALIGN, 0xdb4);
        assert_eq!(GUI_TEXT_SHIFT_X, 0xdbc);
        assert_eq!(GUI_TEXT_SHIFT_Y, 0xdc0);
    }

    #[test]
    fn the_markup_is_one_animation_cell_and_names_our_art() {
        // The cell syntax the engine parses: `{key=value}`, nothing before it, NUL-terminated.
        assert_eq!(
            markup_for(b"cargo_refresh_reset_eng"),
            b"{animation=cargo_refresh_reset_eng}\0"
        );
        assert_eq!(markup_for(b"x"), b"{animation=x}\0");
    }

    #[test]
    fn the_identifier_is_short_inline_and_the_art_names_are_the_expected_set() {
        assert!(
            CONTROL_NAME.len() <= 16,
            "the identifier must fit the inline SSO buffer"
        );
        assert_eq!(CONTROL_NAME.last(), Some(&0));
        assert_eq!(ART_BASE, "cargo_refresh_reset");
        assert_eq!(ART_HOVER, "cargo_refresh_reset_hover");
        assert_eq!(ART_CLICK, "cargo_refresh_reset_click");
    }

    #[test]
    fn a_null_element_is_never_the_control() {
        assert!(!is_control(0));
    }

    #[test]
    fn the_debounce_rejects_a_second_click_in_the_same_window() {
        LAST_CLICK_MS.store(1, Ordering::Relaxed);
        let now = now_ms();
        LAST_CLICK_MS.store(now, Ordering::Relaxed);
        assert!(
            !debounced(),
            "a click within {DEBOUNCE_MS} ms of the last one is a duplicate"
        );
        LAST_CLICK_MS.store(now.saturating_sub(DEBOUNCE_MS + 1), Ordering::Relaxed);
        assert!(debounced());
    }

    #[test]
    fn the_scan_bounds_are_sane() {
        assert!(SCAN_MIN <= SCAN_MAX);
        assert_eq!(NAME_SIZE, 0x20);
    }

    #[test]
    fn each_state_art_maps_to_its_own_switch_state() {
        assert_eq!(switch_state(b"cargo_refresh_reset_eng"), SWITCH_NONE);
        assert_eq!(switch_state(b"cargo_refresh_reset_hover_eng"), SWITCH_HOVER);
        assert_eq!(
            switch_state(b"cargo_refresh_reset_click_eng"),
            SWITCH_PRESSED
        );
        assert_eq!(switch_state(b"cargo_refresh_reset"), SWITCH_NONE);
    }

    #[test]
    fn the_switch_sounds_are_one_per_transition() {
        // Enter, press, leave.
        assert_eq!(
            switch_sound(SWITCH_NONE, SWITCH_HOVER),
            Some((SWITCH_ON, SWITCH_ON_VOLUME))
        );
        assert_eq!(
            switch_sound(SWITCH_HOVER, SWITCH_PRESSED),
            Some((SWITCH_PRESS, SWITCH_PRESS_VOLUME))
        );
        assert_eq!(
            switch_sound(SWITCH_HOVER, SWITCH_NONE),
            Some((SWITCH_OFF, SWITCH_OFF_VOLUME))
        );
        assert_eq!(
            switch_sound(SWITCH_PRESSED, SWITCH_NONE),
            Some((SWITCH_OFF, SWITCH_OFF_VOLUME))
        );

        // Releasing the mouse resolves the hover art again while the cursor is still on the button.
        assert_eq!(switch_sound(SWITCH_PRESSED, SWITCH_HOVER), None);
        // A press with no hover resolve before it still clicks.
        assert_eq!(
            switch_sound(SWITCH_NONE, SWITCH_PRESSED),
            Some((SWITCH_PRESS, SWITCH_PRESS_VOLUME))
        );
        // Repeated resolves of the same state are silent, so a redraw cannot stack sounds.
        assert_eq!(switch_sound(SWITCH_NONE, SWITCH_NONE), None);
        assert_eq!(switch_sound(SWITCH_HOVER, SWITCH_HOVER), None);
        assert_eq!(switch_sound(SWITCH_PRESSED, SWITCH_PRESSED), None);
    }

    #[test]
    fn the_button_click_sound_is_the_stock_one() {
        assert_eq!(BUTTON_CLICK, b"button_01\0");
        assert_eq!(BUTTON_CLICK_VOLUME, 30.0);
        assert_eq!(GUI_SFX_CHANNEL, 0x0b);
    }

    #[test]
    fn the_native_switch_volumes_are_the_engine_ones() {
        // mainMap / miscLabelsIntelBadges pass 10.0, GUI_ClickFunc passes 80.0, both on channel 0xb.
        assert_eq!(SWITCH_ON_VOLUME, 10.0);
        assert_eq!(SWITCH_OFF_VOLUME, 10.0);
        assert_eq!(SWITCH_PRESS_VOLUME, 80.0);
        assert_eq!(GUI_SFX_CHANNEL, 0x0b);
        assert_eq!(SWITCH_ON, b"switch_on\0");
        assert_eq!(SWITCH_OFF, b"switch_off\0");
        assert_eq!(SWITCH_PRESS, b"switch_press\0");
    }
}
