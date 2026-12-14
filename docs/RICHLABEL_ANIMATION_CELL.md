# The `{animation=}` rich-label cell: writer, reader, and why no pixels appear

Research note, 2026-12-13/14, `Highfleet.exe.unpacked.exe` Steam 1.163, image base `0x140000000`.
Every claim is tagged:

- **[code]** read from the listing or the decompiler in Ghidra (`Highfleet.exe.unpacked.exe`), not inferred.
- **[measured]** measured on the files in `AI funnies\163 Highfleet` (the throwaway test install).
- **[probe]** measured at runtime by a log line of `hf_cargo`.
- **[game]** an in-play observation by the mod author.

This document answers `NEXTMESSAGE.md`. The single most valuable result is that the writer and the
reader of an animation cell are now both read in full, and **they are consistent**: the cell is a
plain quad submit through `Gfx_QuadRenderEx`, using nothing but the animation object's own fields and
a fixed set of element fields that the current build already writes. There is no hidden state, no
per-element layout cache and no second parser. So the failure is not a contract violation in the
element; it is either the quad being submitted with an unusable texture, or the label not being
reached at all.

---

## 0. Resolution (2026-12-14, in play)

**The art draws now.** The author moved the six animations out of the bespoke `Static10` canvas and
into `Media\Tex\Static9.res` (an atlas the game already ships and uses), and the cell appeared at once
with no code change. The cell path was never broken: the element, the label, the font, `ambient`, the
scale and the position were all healthy the whole time **[probe, §0.1]**.

So H-A in §10 was the right direction, in its strongest form: a **newly added `Media/Tex` atlas is
not usable as a texture source**, while an edited shipped atlas is. The evidence points at the
texture-array slice registry (`URTexture_EnsureCreated`, `TextureArray_GetFixedDimension` = 4096.0f)
rather than at the 4096x4096 canvas or the PNG content: vanilla's `media.res` includes
`Static10.res`..`Static25.res` while shipping only `Static1`..`Static9`, i.e. **the include list
covers a range the game does not have**, and `StaticN`'s numeric suffix is exactly the slice index
that function parses. That reading is still unproven (the suffix arithmetic was not pinned), but the
practical rule is solid and belongs in every mod here: **add art to an atlas the game already ships,
never to a new `Texture` block in `Media/Tex`.** `Media/Tex_Extra` with a plain PNG is the other
working route (§13).

**The press anomaly was a data typo, not the engine.** The pressed state drew 10x too large and
skewed up-left because `cargo_refresh_reset_click_eng` carried

```text
rect = 3933,4041,800,540      ; 10x the intended 80,54, and 3933+800 = 4733 runs off the 4096 atlas
hotspot = 400,270             ; 10x the intended 40,27
```

and the build's own log said so before anything else was even glanced at: `art
'cargo_refresh_reset_click_eng' (label 14 chars, measured 800x540)` next to `measured 80x54` for
idle and hover **[probe]**. The other five blocks were correct. Corrected in the test install to
`rect = 3933,4041,80,54` / `hotspot = 40,27` (backup `Static9.res.before-clickrect`).

**New engine fact: the animation's rect size is a *layout* input, not just art.** `Gui_LayoutText`
adds the cell's `extentX` to the running x, writes the total to `+0xd70`, and the reader's header
carries the ascent/descent split derived from `extentY - hotspotY` **[code, §2/§3]**. `Text_DrawRichLabel`
then lays the whole label out from `+0xd70` (align 0 = centred: the first cell starts at
`-measuredWidth/2`) and the cell's vertical origin from that split. A cell that is 800x540 instead of
80x54 therefore shifts the quad left by `(800-80)/2 = 360` px and up by roughly
`(540-270)-(54-27) = 243` px — exactly the "couple hundred pixels upwards-leftwards" **[game]** —
and the quad is 10x too big, mostly off the atlas, which is why its bottom-right corner looked like a
stray button. Any wrong `rect` in an `Animation` block moves the label, so **always check the
`measured WxH` line first.**

### 0.1 The probe values that closed the question

One click, `hf_cargo` build `50C7CBC1` **[probe]**:

```text
label 14 chars cap 15 hex '7e010050150000007d007e090000'
vector 0x9d7cb690..0x9d7cb698 cap 0x9d7cb698 entries 1
animated 0xafa0b8b0 [tex 0x4e6a1fa0 blend 0x2 extent 80x54 hotspot 40,27 colour 0x3f800000]
ambient 1.00 scale 1.00/1.00 scalable 0 fontScale 1.00 fontBlend 0x2 glyphs 0 colour 0x0
computed 1.00 opacity 1.00 interactiveOpacity 0.00
markers [0x42:2, 0x42:1] special false hudReady 1 hudMaxLayer 66 screenPos (631, 967)
```

- The label bytes are exactly §2's prediction: `7e 01 0050 15 00 00 7d 00` (header, width 0x0050 =
  80, ascent 0x15 = 21, align 0, `'}'`, 0) then `7e 09 00 00` (one cell, index 0).
- `extent 80x54 hotspot 40,27`, `blend 0x2` (ordinary alpha), `tex` non-null, `ambient 1.00`,
  `computed 1.00`, `glyphs 0` (a cell-only label has no glyphs) **[probe]**:
- `screenPos (631, 967)` is a sane centre-origin screen position for 1920x1080, so
  `Body_UpdateRenderTransform` **does** reach the element — H-E dies.
- The label is therefore drawn and the quad submitted: **H-B dies too** (the plain text was a valid
  control after all), and so do H-C (ambient) and H-D (stale handle, the pointer is stable across
  clicks).

One correction to this note's own earlier reading: `+0x958` is **not** a frame counter. It prints
garbage that changes every click (`-1308842652`, `1225561104`, ...), but our element and the GOLD
sibling print the **same** garbage value in the same report, so it is written once per frame for
both. Use it as "written this frame" by comparing with a sibling, not as a number. Also note the
element and GOLD now both report `hudReady 1 hudMaxLayer 66`, so the earlier "GOLD has no marker
records" observation was a snapshot taken before the panel's first frame and should not be used as
evidence about the draw path.

---

## 1. Answer up front

An `{animation=NAME}` cell is **not** a glyph and not a special renderer: `Text_DrawRichLabel` calls
`Text_ProcessTildeDirectives` once per string byte, and the byte pair `~` `9` (id **9**) makes that
function **draw the quad itself** and advance the index past the cell's two index bytes **[code,
`0x140164f60`-`0x1401650df` writer / `0x140162190`-`0x140162290` case 9]**. Its `setSpriteFields`
call is at `0x14016220e` and its `Gfx_QuadRenderEx` at `0x140162274`; case 8's are `0x140161fee` and
`0x14016204a` **[code]**.

The cell's inputs are exactly:

```text
element +0xd28 .. +0xd30   the per-element vector of animation handles (begin/end)
element +0xd08 / +0xd18    the laid-out cell string and its length
element +0x91d, +0x920     scalable, Body.scale.x     } label scale
element +0xda8, +0xd88     font scale, font name      } font
element +0x98c             computedOpacity            } colour alpha
element +0xa14             ambient                    } quad scale  <-- can zero the quad
element +0xd70 / +0xd7c    label width, glyph count   } alignment / loop budget
element +0x138, +0x95c/+0x960  angle and screen position }
animation (+0x188, +0x18c, +0x198, +0x19c)  extents and hotspot
animation (+0x160, +0x168)                  texture and blend flags
```

Every one of those element fields is written by the current build recipe or by `Gui_LayoutText`
except `+0xdac` (fontBlend), `+0xd84` (label colour override) and `+0xca4` (interactiveOpacity) — and
**`Body_ConfigureGuiShell` does not write those three either**, so a hand-built element is not
missing anything a native one has **[code, §5]**. Those three therefore cannot explain the symptom
and must not be chased.

The remaining causes are ranked in §10. The two that fit "everything healthy, still no pixels" are:

1. the quad is submitted but samples nothing (the bespoke `Static10` atlas), and
2. the label is never drawn for this element because the element's draw virtual is not called —
   the plain `RESET` text is then *not* a control, and the visible text comes from
   `Gui_RenderElementPass` instead.

§11 gives the two probes that separate them without a new hook, and §12 the three questions only the
author can answer.

---

## 2. The record the writer emits

`Gui_LayoutText 0x1401636d0` (GUI vtable `+0x2d8`) first appends a fixed **10-byte header** and then
lets the markup parser append cells. The header bytes are appended literally in this order, in the
first third of the function (the ten `String_GrowAppendChar`/inline-append pairs before
`DAT_1439e7fd0 = length - 8`) **[code]**:

```text
byte 0   '~'   0x7e
byte 1   0x01        header directive id
byte 2   'H'        later overwritten with width>>8
byte 3   'L'        later overwritten with width&0xff
byte 4   'O'        later overwritten with (char)ascent
byte 5   'A'        later overwritten with (char)align (+0xdb4)
byte 6   0x00       never overwritten
byte 7   'S'        later overwritten with (char)tab width
byte 8   '}'  0x7d  chosen because 0x7d*256 = 32000 = the reader's bias constant
byte 9   0x00
```

`Gui_LayoutText` computes `DAT_1439e7fd0 = length - 8` (= 2) and patches `str[2]..str[9]` after the
markup parse (width hi/lo, ascent, align, tab width, `'}'`, `0`), then writes `+0xd74` = height,
`+0xd70` = max width and `+0xd7c` = `+0xd78` **(glyph count)** at `0x140164000`-`0x14016401e`
**[code]**. A label with one animation cell is therefore 14 bytes: `10 header + 4 cell` — which is
exactly what the build logs (`label 14 chars`) **[probe]**.

The `{animation=NAME}` branch of the directive handler (GUI vtable `+0x2e0` = `0x140164180`) is
**[code, `0x140164fa6`-`0x1401650df`]**:

```text
0x140164fb2  CMP  R12,9                 ; key length must be 9
0x140164fbf  LEA  RDX,[0x140363758]     ; "animation"
0x140164fc6  CALL 0x14033659a           ; key compare
0x140164fe0  MOV  RCX,[0x143a119e8]     ; Media_res
0x140164fe7  CALL 0x140170230           ; ResManager_GetAnimation(media, name)  -> handle
0x140164ff7  JZ   0x140165821           ; null -> bail out of the directive
0x140164ffd  CALL 0x14016cf50           ; hgeAnimation_Restart(handle)
0x140165005  LEA  RCX,[R14+0xd28]       ; the vector
0x140165013  MOV  RDX,[RCX+8] / SUB / SAR RDI,3   ; EDI = (end-begin)/8 = new index
0x140165020  MOV  [RDX],RBX / ADD qword [RCX+8],8 ; *end = handle; end += 8  (or grow at 0x14016502f)
0x1401650c9  ADD  [0x1439e7f9c],ECX     ; running x += (int)(extentX*0.5*... ) = 80
0x1401650cf  MOV  DL,0x7e ; append '~'
0x1401650dd  MOV  DL,0x09 ; append 9        -> jumps back to the shared emit at 0x140164f6b
0x140164f77  MOV  EDX,EDI ; SHR EDX,8      ; hi byte
0x140164f88  MOVZX EDX,DIL                 ; lo byte
0x140164f98  MOV  byte [0x1439e7fdc],1     ; "this label has content"
```

So the cell record is `~ 09 hi lo`, big-endian 16-bit index, and the index is the position the handle
occupies in `+0xd28` **before** the push **[code]**. The same emit path is also reached by a second
directive that writes id **8** (`MOV DL,0x8` at `0x140164f69`); in the reader, 8 and 9 share the
vector lookup and differ only in that 9 calls `hgeAnimation_Update` and adds the element's angle
**[code]**.

Cell metrics are read from the animation object, not from the art: width `+0x188`, height `+0x18c`,
hotspot y `+0x19c`, and the font's line height `+0x1008`
**[code, `0x140165034`-`0x1401650dd`]** — an 80 x 54 cell for our art, which is why the log's
`measured 80x54` proves the cell record exists and is sized right **[probe]**.

---

## 3. The reader: `Text_ProcessTildeDirectives`, case 9

`Text_DrawRichLabel 0x140169420` walks `str` from index **10** (`local_res8[0] = 10`) to
`+0xd18` and calls `Text_ProcessTildeDirectives 0x140161ae0(element, &str, &index)` for every byte
**[code, `0x140169788`-`0x1401698a0`]**. That function returns 0 unless the current byte is `~`, in
which case it consumes the cell and returns 1.

Case 9, in full **[code, `0x140162190`-`0x140162290`]**:

```c
uVar17 = (str[i+2] << 8) | str[i+3];          /* the index */
*index = i + 3;                                /* caller then ++ -> i + 4 */
if (uVar17 < (*(long long *)(element + 0xd30) - *(long long *)(element + 0xd28)) >> 3
    && (quad = *(GfxQuad **)(*(long long *)(element + 0xd28) + uVar17 * 8)) != 0) {
    originY_saved = quad->+0x19c_based_originY;
    half_line     = (int)(g_textScale * font->+0x1008 * 0.5);
    height        = (int)((quad->extentY - quad->originY) * base * renderScale + half_line);
    width         = (int)(quad->extentX * base);           /* base = g_textBaseScale, 1.0 */
    alpha         = clamp(element->computedOpacity * 255)
    x             = (int)(width * 0.5 + runningX + originScreenX);
    y             = (int)(runningY + originScreenY + half_line);
    if (g_textRenderScale == 1.0) hgeAnimation_Update(quad);
    setSpriteFields(quad, alpha << 24 | 0x00ffffff, -1);
    quad->+0x16c  = 1.0f;
    quad->originX = (int)(quad->extentX * 0.5);
    Gfx_QuadRenderEx(quad, x, y, /*angle*/ DAT_1439e7fcc + element->angle,
                     /*hscale*/ base * renderScale, /*vscale*/ 0.0);
    quad->originX = originX_saved;  quad->originY = originY_saved;
    runningX += width;
    if (DAT_1439e7fac < height) DAT_1439e7fac = height;
}
```

`Gfx_QuadRenderEx 0x140172aa0` is `Gfx_QuadSetGeometry(quad, x, y, angle, h, v)` (`v == 0` means
`v = h`) followed by HGE vtable slot `+0x2e0` = `Gfx_SubmitQuadA 0x140085f40`, which is
`Render_SetBlendState(hge, quad+0x168)` + the shader's `EmitVerticesA`
**[code]**. There is **no texture gate and no null check** anywhere on that path — a quad with a bad
texture is still submitted **[code]**.

Consequences worth keeping:

- The **quad is centred on the pen position** because the reader forces `originX = extentX/2`; the
  hotspot y (`+0x19c`) is left alone. So a cell with `hotspot = 40,27` lands on the element's box, and
  the label's vertical origin is the box top (`Gui_Draw` passes `screenPos.y - size.y/2`).
- `g_textRenderScale` is the element's **`ambient` (`+0xa14`)** — `Gui_Draw` passes
  `(body->base).ambient` as the third argument and `Text_DrawRichLabel` stores it in
  `g_textRenderScale` **[code]**. `ambient == 0` draws the cell at scale 0, i.e. **invisible, while
  the plain text (which never reads ambient) stays visible**. This is the only single element field
  that reproduces the symptom with everything else healthy.
- `+0xd7c` is the **number of glyph characters** the layout appended (`+0xd78`). The glyph loop's
  budget is `+0xd7c + 1` and is decremented **only when a glyph quad is submitted**
  **[code, `0x140164018`, `0x14016978e`]**, so cells never consume it: a label may carry any number of
  `{animation=}` cells. The `+1` covers the case where `+0xd7c` is stale or 0 (a `Gui.str` written
  without a layout) — that label then draws exactly its first glyph.
- `+0xd84` (label colour override) is only read for glyphs; an animation cell always gets
  `alpha<<24 | 0xffffff` **[code]**.
- The reader re-initialises every global it uses at entry (`DAT_1439e7f9c`..`DAT_1439e7fe0`, the font
  handle, the origin and the scales, including `DAT_1439e7fdc = 0` at `0x1401695f4`) **[code]**, so a
  `Gui_LayoutText` for *another* element cannot corrupt our cell. The `DAT_1439e7fdc = 1` the writer
  sets is only a "the label has content" flag for the layout, and nothing in the draw reads it.

---

## 4. Every element field the cell reads, and who writes it

| field | read by | written by | status in this build |
|---|---|---|---|
| `+0xd18` length | draw gate | `Gui_LayoutText` | 14 **[probe]** |
| `+0xd20` capacity | string access | layout / constructor | 0xf (inline) |
| `+0xd08` bytes | cell walk | layout | `~1HLHLOA..`+`~9 00 00` |
| `+0xd28/+0xd30` vector | cell lookup | layout (empties, then pushes) | 1 entry |
| `+0x91d` scalable | scale choice | build (`0`) | 0 |
| `+0x920` `scale.x` | label scale | build (`1.0`) | 1.0 **[probe]** |
| `+0x98c` computedOpacity | quad alpha | `Body_UpdateRenderTransform` each frame | 1.0 at bind **[probe]** |
| `+0xd88..+0xda0` font name | `Font_SetupByName` | build (`flash_large`) | resolves (layout works) |
| `+0xda8` font scale | `g_textScale` | build (`1.0`) | 1.0 |
| `+0xdac` **fontBlend** | `Font_SetGlyphParam` | **nobody** | uninitialised (see §5) |
| `+0xa14` **ambient** | **quad scale** | build (`1.0`) | 1.0 at build; never logged at draw |
| `+0xd70` label width | alignment | layout | 80 |
| `+0xd7c` glyph count | glyph budget (cells ignore it) | layout | 0 (a cell-only label has no glyphs) |
| `+0xd84` colour override | glyphs only | **nobody** | uninitialised, irrelevant to the cell |
| `+0xca4` interactiveOpacity | opacity fade | **nobody** | uninitialised (see §5) |
| `+0x138` angle | quad rotation | `Body` constructor | 0 |
| `+0x95c/+0x960` screen pos | **quad position** | `Body_UpdateRenderTransform` | never captured after a frame |

---

## 5. The fresh-element audit: `New` is `malloc`, and the native initializer writes no more than we do

`New 0x140334094` is `malloc(size)` with an allocation-failure loop — **it does not zero**
**[code]**. `GUI_DefaultConstructor 0x14012a910` and `Body_Constructor 0x140015ed0` write a finite
list of fields, not a memset **[code]**.

`Body_ConfigureGuiShell 0x14016a350` (the native initializer) writes: identifier `+0xa40`, text
`+0xca8`, the four backnames `+0xab8/+0xad8/+0xaf8/+0xb18`, fontname `+0xd88`, font scale `+0xda8`,
meta `+0x1c0`, gui/scalable/shake `+0x91c/e`, **ambient `+0xa14` = 1.0**, helpIndex `+0xa34`,
layer `+0x1f0`, and the body flags, then `CreateShell` **[code]**.

It writes **no** `+0xdac`, **no** `+0xd84`, **no** `+0xca4` **[code]**. So those three are
uninitialised for every native element as well, which means:

- they are **not** a difference against vanilla;
- they cannot be the cause of a symptom vanilla does not have;
- but they *are* a nondeterminism in this mod's element (a fresh-element build should write them
  anyway, `fontBlend = 2` and the two zeroes, so a run is reproducible). This is a determinism fix,
  not a fix for the missing art.

Conclusion: **the hand-built element is field-complete for the animation cell.** Nothing in the
recipe is missing that a vanilla rich label has.

---

## 6. The art: measured, and one premise of the handoff is wrong

`Media\Tex\Static10.res` in the test install is 990 bytes and contains **one `Texture` block and the
six `Animation` blocks, nothing else**; every line ends CRLF and no LF-only line exists
**[measured]**. The block format is byte-for-byte the vanilla format (`Static1.res` uses the same
seven keys) **[measured]**.

`Static10.png` is **4096 x 4096, 32bpp ARGB** — which matters, because the engine's `Media/Tex`
loader is a **texture array with a hardcoded 4096.0f slice dimension**
(`TextureArray_GetFixedDimension 0x140170b80` returns `0x45800000`) **[code]** — so the size is right
**[measured]**.

Alpha and colour over the six rects (mean alpha, opaque pixels of 4320, channel range) **[measured]**:

| rect | mean α | α min/max | opaque | non-zero | R/G/B range |
|---|---|---|---|---|---|
| 1,1,80,54 | 243.9 | 0/255 | 3975 | 4195 | 0..223 |
| 1,55 | 240.5 | 0/255 | 3980 | 4132 | 0..219 |
| 1,109 | 240.0 | 0/255 | 3947 | 4128 | 0..197 |
| 1,163 (`_eng`) | 239.6 | 0/255 | 3878 | 4125 | 0..223 |
| 1,217 | 239.6 | 0/255 | 3941 | 4122 | 0..223 |
| 1,271 | 239.5 | 0/255 | 3939 | 4120 | 0..206 |

So the art is present, mostly opaque and mid-grey: **a black rectangle, a missing atlas or an
additive-blend ghost would all be visible as *something*.** "Nothing at all" points at α = 0 at
sample time (texture not bound / wrong slice) rather than at black art.

**Correction to the handoff's H5 argument.** The handoff says `texture = Static10` is "the game's own
4096x4096 atlas, so the texture itself is proven by every other Static10 art in the game". That is
false in this install:

- a scan of every `.res` under `Media\` finds **six** references to `Static10`, all six in
  `Static10.res` itself, i.e. **ours** **[measured]**;
- `Static10.png` is 123,537 bytes against 8.7–18.6 MB for `Static1..Static9`, and the file and its
  `.res` were written on 2026-12-13 23:04/23:07 while the rest of the folder is the shipped set
  **[measured]**;
- `Media\media.res` does include `Static10.res` at line 75 (and tolerates the missing `Static11..25`),
  so the include line is vanilla and the *content* is a bespoke canvas **[measured]**.

`Static10` therefore has **no other user in the game**: it is not "proven". It is exactly the one
`Media/Tex` atlas whose content, slice naming and registry entry nothing else exercises. That moves
H5 from "argued against" to **the leading candidate**, and it is cheap to eliminate (§11, P1).

---

## 7. The `Media/Tex` texture machinery, as far as it is read

- `ResManager_GetAnimation 0x140170230` = `CopyNameIntoMedia_(media, 8, name)` then the descriptor's
  vtable `+8` **[code]**. Bucket 8 = animations.
- `URAnimation_CreateObject 0x140178d50` = `New(0x1c8)`, `URTexture_EnsureCreated(media,
  descriptor+0xa0 /*the texture name*/, descriptor+0x88 /*resgroup*/)`,
  `hgeAnimation_Constructor(...)`, then `setSpriteFields(colour = descriptor+0x14c)`,
  `+0x16c = descriptor+0x150`, **`quad->blendState (+0x168) = descriptor+0x148`**,
  `originX/originY = descriptor+0x140/+0x144`, `Gfx_QuadSetFlip`, `hgeAnimation_SetMode`, and caches
  the object at `descriptor+0x90` **[code]**.
  So the animation's blend, colour and hotspot are all *data* from the `.res` block, identical in
  kind to every vanilla animation; a difference here would have to come from the parser defaults, and
  our block carries exactly the same keys as vanilla.
- `URTexture_EnsureCreated 0x140170420` looks the name up in bucket 2, and on a miss loads the file
  by name through HGE slot `+0x310` and caches a 0x128-byte object at `+0x90` **[code]**. On a hit it
  takes a **slice path**: it strips the last character of the name, searches bucket 2 for that
  stripped key, and returns `node->+0x40[atoi(<last one or two characters>) - 1]` with **no bounds
  check** **[code, `0x1401704ca`-`0x14017052d`]**. `TextureArray_GetFixedDimension` returning a
  constant 4096.0f confirms `Media/Tex` is a texture *array*, so a numeric suffix is meaningful here.
  The exact suffix arithmetic was not fully pinned (two-digit vanilla names such as `Background10`
  demonstrably work, so a naive `last digit - 1` reading cannot be the whole story), but the shape is
  clear: **the atlas name is parsed for its slice index, and `Static10` is the only name in the tree
  that exercises that parse with no sibling to compare against.**
- `Texture_Load 0x14016cd50` shows `MessageBoxA("Texture not found")` when the HGE load fails
  **[code]** — a hard load failure is *loud*, and the author has not reported a message box, so the
  file is being found. That argues for "found but wrong slice / wrong object", not "missing".

This is the only place in the whole chain where our content is structurally different from the
game's, which is why §11 P1 attacks it first.

---

## 8. Who draws the label, and why the plain text is a weaker control than it looks

`Text_DrawRichLabel` has exactly **three** callers **[code, xrefs]**:

| caller | site | draws |
|---|---|---|
| `Gui_Draw 0x140166420` (GUI vtable `+0x238`) | `0x14016727f` | `Body_Draw`, plain text, **rich label**, flash overlay, `+0x350` |
| `Panel_Draw 0x140167310` (Panel vtable `+0x238`) | `0x1401675ab` | caption (offset `(x-w/2+30, y-h/2+25)`) and **rich label**, then `+0x2d0`, `Body_Draw`, `+0x350` |
| `Body_UpdateShellTrajectory 0x140167610` | `0x140167bd2` | unrelated (shell) |

Inside `Gui_Draw` the plain text is drawn **before** the rich label and there is no early return
between them when the font resolves; a null font returns from *both* **[code]**. So *if* the visible
`RESET` really comes from `Gui_Draw`, then `Text_DrawRichLabel` ran for the element in the same
frame, and the only remaining failure is inside the quad submit.

The caveat is the last vtable call: `Gui_Draw` ends with slot `+0x350` = `Gui_DrawElement
0x14012e7e0` → `Gui_RenderElementPass 0x14014f370`, which is the per-element content pass and which
reads the font name `+0xd88`, the font scale `+0xda8`, `clickable +0xca0` and `backname +0xab8`
**[code]**. If that pass is what paints the `RESET` text on this panel (it has its own text path),
then the control is invalid and "the label is never drawn" becomes a live candidate again. This is a
code-unsettled point because `Gui_RenderElementPass` is too large to decompile (6,642 instructions).

Supporting observation: the visible **`MAPMODE_CARGO_GOLD`** sibling has `hudReady 0`,
`hudMaxLayer 0` and **no marker records at all** **[probe]**, yet it is on screen **[game]**. So
visibility on this panel does **not** require a HUD marker record, which means this subtree is
painted by something other than the marker pass — and our element's type-1 record, registered once at
build time by an explicit `Body_UpdateHudMarkers(gui, 1)`, is not proof that `Gui_Draw` is called.

**This is now the cheapest thing to settle:** one click and the existing report prints
`frameStamp`/`screenPos`. `+0x958` is written by `Body_UpdateRenderTransform` in the pass that also
computes `+0x95c/+0x960` **[code]**, so a non-zero stamp plus a plausible screen position proves the
draw pass reaches the element; stamp 0 proves it does not.

---

## 9. Ruled out

1. **Layout, markup, font, resource lookup** — 14 bytes = 10 header + 4 cell, `measured 80x54`,
   every hover/press re-lays it **[probe + code]**.
2. **The cell record contract** — writer and reader agree byte for byte (`~ 09 hi lo`, BE16 index,
   index < end-begin, `hgeAnimation_Restart` before the push) **[code]**.
3. **Element field completeness** — nothing native has that this element lacks, because
   `Body_ConfigureGuiShell` writes no more than the build does **[code]**.
4. **The draw scale `+0x920`** — measured 1.0; the write is kept only for determinism **[probe]**.
5. **`+0xd84`, `+0xdac`, `+0xca4` being uninitialised** — also uninitialised for native elements
   **[code]**; and `+0xd84` does not touch animation cells at all.
6. **The loop budget `+0xd7c`** - it is decremented only on a glyph submit, so cells cannot be dropped
   by it **[code]**. (It caps a *glyph* walk at `+0xd7c + 1`, which matters only when the string was
   not laid out.)
7. **Cross-element global corruption** — the draw re-initialises every global it uses **[code]**.
8. **The art being black or empty** — mean α 240 over 4,000 opaque pixels per rect **[measured]**.
9. **A texture load failure** — *corrected 2026-12-14*: the `MessageBoxA("Texture not found")` is
   reachable when the HGE load fails, and **no box appeared for the bespoke `Static10`**, so the file
   was found and the failure was silent (an unusable/absent texture-array slice). Do not treat an
   absent message box as proof that the texture is good.
10. **`.res` encoding** — all CRLF, vanilla key set **[measured]**.

---

## 10. Ranked candidates that remain

*Status 2026-12-14: closed by §0 — H-A was the mechanism (a bespoke `Media/Tex` atlas is unusable),
H-C/H-D/H-E were disproved by the probe values in §0.1, H-B died with them. The list is kept in its
original reasoning order.*

**H-A (top). The `Static10` slice is not the texture we think.** `Static10` is a bespoke 4096² atlas
with no other user in the game **[measured]**, `Media/Tex` is a texture *array* addressed by a parsed
name suffix with no bounds check **[code]**, and a wrong/foreign slice would sample α = 0 and produce
exactly "no art, no black rectangle, nothing". Nothing else in the chain is structurally unusual.
→ §11 P1 settles this in one launch.

**H-B. The label is not drawn, and the visible text comes from `+0x350`.** `GOLD` is visible with no
marker record **[probe/game]**, so the panel subtree has a draw path that bypasses `Gui_Draw`; if
`Gui_RenderElementPass` is that path and it does not call `Text_DrawRichLabel`, no cell can ever
appear regardless of the art **[code, §8]**. → §11 P2 (`frameStamp` on click) and P3 (seam draw)
settle it.

**H-C. `ambient (+0xa14)` is not 1.0 at draw time.** It is the quad *scale* **[code]**; 0 makes the
cell zero-sized while the plain text stays. The build writes 1.0 but **the draw value has never been
logged** **[probe gap]**. → the P2 report adds it.

**H-D. The handle in `+0xd28` is stale.** The vector stores the *live object* pointer; the media
manager caches it at `descriptor+0x90` and `URAnimation_Release 0x1401789a0` can free it
**[code]**. A layout-then-release-then-draw sequence would leave a freed pointer. Cheap to check in
P2 by comparing the vector entry with a fresh `ResManager_GetAnimation` result.

**H-E. The screen position is not the button.** `+0x95c/+0x960` are written per frame; if the
transform pass never reaches the element, the cell is drawn at the screen centre (or at a stale
position) and the box stays empty **[code]**. This is the author's question 1, not something the
listing can answer.

---

## 11. Probes, cheapest first

### P1 — one file, no rebuild: prove whether the cell path works at all

In the test install only, replace the *texture and rect* of the six animations with a **proven
Static1 rect of the same size and hotspot**, which the install already has:

```text
Animation cargo_refresh_reset_eng
{
 texture = Static1
 rect = 4011,3708,80,54      ; button_02_on
 hotspot = 40,27
 zorder = 0.000000
 resgroup = 0
 frames = 1
}
```

`button_02_on` is 80x54 / hotspot 40,27 in `Static1.res` and its rect measures mean α 243.8 with
4,011 opaque pixels **[measured]**, so it cannot be invisible by itself.

Edit all six blocks (the art resolves to `cargo_refresh_reset_eng` for any language other than
Russian and to `cargo_refresh_reset` when `coreLanguage == 1`, so the resting state is the `_eng`
base when in English), and keep the animation names unchanged — only `texture` and `rect` move.

Three outcomes, all conclusive:

- **A grey `button_02` frame appears on the box** → the cell path is fine, `ambient`/`scale`/
  position are fine, and **H-A is confirmed**: `Static10` (or its slice) is what fails.
- **Nothing appears** → the cell path is not reached for this element (**H-B**), and the fix is the
  §13 fallback, not the art.
- **Something appears at the wrong place** → **H-E**; read the position from the click-time report.

This also tests the *name* hypothesis for free: repeat with a `Texture` block named without a
trailing-digit ambiguity (e.g. move the art to `Media\Tex_Extra\CargoReset.png` with
`Texture CargoReset { filename = Media/Tex_Extra/CargoReset.png resgroup = 0 }`), which is the one
custom-texture route that is verified working in a rich label
(`{animation=HGBB_ICON}`, CCU v0.2.67, `hf_notes/docs/findings/engine/gui-supplies-room-hover-tooltip.md`).

### P2 — log-only, this build

The click report already exists; it needs the six draw-time fields and the label bytes:

```text
str hex (<= 18 bytes), +0xd18, +0xd20
+0xd28 / +0xd30 / +0xd38, and entry[0]
+0xa14 ambient, +0x91d scalable, +0x920, +0xda8, +0xdac
+0x98c computedOpacity, +0x8f8 opacity, +0xd7c glyph count, +0xd84
entry[0] fields: +0x160 texture, +0x168 blend, +0x188/+0x18c extents, +0x198/+0x19c hotspot, +0x118
frameStamp, screenPos      (already there)
```

One click then closes H-C and H-D and confirms §2/§3 on live data.

### P3 — seam draw (only if P1 is inconclusive)

Draw three quads from a per-frame seam at a fixed screen position, side by side: our
`cargo_refresh_reset_eng`, a vanilla `button_03_on`, and the same rect taken from `Static1`. The
three-quad version answers "new texture" vs "new rect" vs "cell path" in one frame. The safest seam
is not one of the two draw functions (their prologues save `RAX = RSP` into the caller's shadow
space and cannot be replayed from a trampoline); use a per-frame body pass and filter to the cargo
panel, and log the quad fields it draws.

### P4 — diff against a working vanilla cell

Log the other two `Text_DrawRichLabel` callers' elements: the ammo tooltip built by
`Gui_BuildBuyAmmoPanel 0x1401cc2a0` has `{animation=<sign_ammo>}` in its markup. Its element is built
by `Body_ConfigureGuiShell`, so the only fields that can differ from ours are the vector, the label
bytes and the animation object — a diff that is now short enough to read in one log line.

---

## 12. Questions only the author can answer

1. Is the visible `RESET` **on the 80x54 box**, or somewhere else (the screen centre)?
   Centre ⇒ `Body_UpdateRenderTransform` never ran ⇒ H-E, and the whole positioning chain is suspect.
2. Is there **anything at all** on the box in any state (hover, press, the frame after a click): a
   dark rectangle, a flicker, a shifted copy?
3. A screenshot of the cargo panel with the button area visible.

---

## 13. If the cell path is unreachable from outside

Then say so and stop: draw the art from a **render seam** at the element's `screenPos`
(`Body_UpdateRenderTransform` / M11), or attach the button to `MAPMODE_FLEET` (stage `0x41`) whose
sprite/marker path is live, as recorded in `docs/MOD_HISTORY.md`. Both keep the click routing that
already works.

For the art itself, the verified-good route is the one `hf-ccu` ships: a **plain PNG in
`Media\Tex_Extra`** (not a 4096 atlas, not `Midground7`) with its own `Texture` and `Animation`
block, used as an `{animation=}` cell in a rich label **[game, CCU v0.2.67]**. That combination is the
only custom-texture rich-label route in this workspace with an in-play record.

---

## Appendix: addresses and offsets used above

| name | address | note |
|---|---|---|
| `Gui_Draw` (GUI vtable `+0x238`) | `0x140166420` | plain text then `Text_DrawRichLabel` |
| `Panel_Draw` (Panel vtable `+0x238`) | `0x140167310` | own caption + own rich label |
| `Body_UpdateShellTrajectory` | `0x140167610` | third caller, unrelated |
| `Text_DrawRichLabel` | `0x140169420` | byte walk from index 10 |
| `Text_ProcessTildeDirectives` | `0x140161ae0` | case 8 = static cell, case 9 = animation cell |
| `Gui_LayoutText` (vtable `+0x2d8`) | `0x1401636d0` | 10-byte header, writes `+0xd70/+0xd74/+0xd7c` |
| directive handler (vtable `+0x2e0`) | `0x140164180` | `{animation=}` branch at `0x140164fa6` |
| `ResManager_GetAnimation` (`loadMediaByName_`) | `0x140170230` | bucket 8, then descriptor vtable `+8` |
| `URAnimation_CreateObject` | `0x140178d50` | `New(0x1c8)`; blend from descriptor `+0x148` |
| `hgeAnimation_Restart` | `0x14016cf50` | called by the writer before the push |
| `hgeAnimation_Update` | `0x14016d490` | called by the reader when render scale is 1.0 |
| `URTexture_EnsureCreated` | `0x140170420` | bucket-2 lookup, slice path, `MessageBoxA` on failure via `Texture_Load` |
| `TextureArray_GetFixedDimension` | `0x140170b80` | returns `4096.0f` |
| `Texture_Load` | `0x14016cd50` | `"Texture not found"` message box |
| `Gfx_QuadRenderEx` | `0x140172aa0` | `SetGeometry` + HGE slot `+0x2e0` |
| `Gfx_SubmitQuadA` | `0x140085f40` | `Render_SetBlendState(quad+0x168)` + emit |
| `Gui_DrawElement` (vtable `+0x350`) | `0x14012e7e0` | thunk to `Gui_RenderElementPass 0x14014f370` |
| `New` | `0x140334094` | `malloc`, **not zeroed** |
| `GUI_DefaultConstructor` | `0x14012a910` | writes a field list, not a memset |
| `Body_Constructor` | `0x140015ed0` | same |
| `Body_ConfigureGuiShell` (vtable `+0x2c0`) | `0x14016a350` | writes ambient 1.0; **no** `+0xdac/+0xd84/+0xca4` |
| `Font_SetupByName` | `0x1401a8710` | `LoadNameIntoMedia`, size, `Font_SetGlyphParam`, colour |
| `Media_res` | `0x143a119e8` | |

Element (`Gui`/`Body`) fields: `+0x138` angle, `+0x218/+0x21c` size (hit box),
`+0x8f8` opacity, `+0x91d` scalable, `+0x920/+0x924` scale, `+0x958` frame stamp, `+0x95c/+0x960`
screen pos, `+0x98c` computed opacity, `+0xa14` ambient, `+0xca0` clickable, `+0xca2` textable,
`+0xca4` interactive opacity, `+0xca8` text (+0xcb8 length), `+0xd08` rich label (+0xd18 length,
`+0xd20` capacity), `+0xd28/+0xd30/+0xd38` animation vector, `+0xd40` link vector, `+0xd70/+0xd74`
label size, `+0xd78` glyph writes, `+0xd7c` glyph count, `+0xd84` glyph colour override, `+0xd88`
font name, `+0xda8` font scale, `+0xdac` font blend, `+0xdb4` align, `+0xdbc/+0xdc0` text shift.

Animation object (`hgeAnimation`, 0x1c8 bytes): `+0x118` colour, `+0x160` texture, `+0x168` blend
flags, `+0x16c` ambient/glyph float, `+0x188/+0x18c` extents, `+0x198/+0x19c` hotspot,
`+0x1ac` playing, `+0x1b4/+0x1bc` time/step, `+0x1c0` frame count.
