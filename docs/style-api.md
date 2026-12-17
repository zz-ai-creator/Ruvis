# Native style API

[简体中文](style-api.zh-CN.md)

Enable `ui`, import `ruvis::ui` and check `CAPABILITIES.contains(&("native-style", 1))`. Existing constructors and Change variants remain usable. Apply layout and visual changes as usual, then setters before render.

- Hide with Style.display = taffy::Display::None via Change::Layout. Restore original Style. All descendants always clip to ancestor boxes. For overflow hidden use default clipping. For automatic vertical scrolling use scene.set_scroll_y(h, true)? and set Style.overflow.y to taffy::Overflow::Scroll with zero scrollbar width. Pass false to remove auto scrolling. Existing scroll_range, scroll_to and wheel.
- Ink::Rgba(u32) packs 0xRRGGBBAA. Use Visual::Panel(ink, 0.) for a decorated panel. Set Style.border to uniform logical lengths for layout AND painting. No second width.
- Exact signatures (all structs Clone + Debug + Default + PartialEq, Shadow and ControlState also Copy). All lengths logical px.

```rust
pub struct Decoration {
    pub radii: [f32; 4], // TL TR BR BL
    pub border: Option<Ink>,
    pub shadow: Option<Shadow>,
}
pub struct Shadow { pub x:f32, pub y:f32, pub blur:f32, pub spread:f32, pub color:Ink }
pub enum TextAlign { Left, Center, Right }
pub struct TextStyle {
    pub families: Vec<String>,
    pub line_height: Option<f32>,
    pub align: TextAlign, // Left (default), Center, Right
    pub wrap: bool, // default false
    pub ellipsis: bool, // single line only
}
pub struct ControlState { pub hover:bool, pub pressed:bool, pub focus_visible:bool, pub disabled:bool }
pub enum Appearance { Light, Dark } // Copy, default Light
impl Scene {
    pub fn set_scroll_y(&mut self,h:Handle,enabled:bool)->Result<(),Error>
    pub fn set_decoration(&mut self,h:Handle,value:Decoration)->Result<(),Error>
    pub fn set_text_style(&mut self,h:Handle,value:TextStyle)->Result<(),Error>
    pub fn set_disabled(&mut self,h:Handle,disabled:bool)->Result<(),Error>
    pub fn control_state(&self,h:Handle)->Result<ControlState,Error>
    pub fn pointer_move(&mut self,x:i32,y:i32)
    pub fn pointer_leave(&mut self)
    pub fn appearance(&self)->Appearance
    pub fn set_appearance(&mut self,value:Appearance)
}
```

Use Visual::Text with set_text_style. Register eligible nodes with control. Read state and appearance from the frame callback. Desktop tracks system appearance, headless clients can inject it. Explicit light/dark overrides are client policy.

## Scope and defaults

- Use `Position::Relative` or `Absolute` for signed insets. Static items ignore offsets. Render before reading geometry or routing input. Hidden nodes retain handles and leave focus traversal. Descendants clip to rectangular ancestor bounds. Automatic scrolling supports downward overflow and excludes manual and virtual viewports. Prevent flex shrink on content intended to overflow.
- Use a panel parent and a separate text child for combined content. The four radii clamp at half the shorter side. Only uniform borders and one outer shadow are supported. Blur uses smooth distance falloff. A fully clipped panel has no shadow. Panel alpha affects its paint only.
- Text uses the first available exact family or generic `sans-serif`, `serif`, `monospace`, then system glyph fallback. Default line height is 1.4 em. Wrapping breaks long words at glyph boundaries. Single-line ellipsis preserves grapheme boundaries and draws nothing if the mark cannot fit. Combining wrap and ellipsis returns `Error::Invalid`. Text options target labels. The single-line editor has separate metrics.
- Interaction flags are read on demand. Disabled controls retain semantics and reject activation. Headless appearance starts light. Desktop reads the window theme at creation and on theme changes. Apply colors in the client. Style setters operate individually outside `apply`.
