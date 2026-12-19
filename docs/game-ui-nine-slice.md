# Nine-Slice Resize

1. Place a bitmap or layered PSD as an embedded or linked Smart Object and select its image thumbnail.
2. Open the **Properties** panel and expand **Nine-Slice Resize**.
3. Choose **Edit Guides on Canvas** and drag the four guide lines to partition the corners. Enter target width and height only if you need a precise output size.
4. Choose **Apply Nine-Slice**. After applying it once, you can also select the same layer, press **Ctrl+T** (**Cmd+T** on Mac; on the Web use the **Free Transform** button or **Edit → Free Transform**, because the browser may reserve the shortcut), drag a side or corner, then press Enter to apply or Esc to cancel. A side drag keeps the opposite side fixed. Dragging past the borders stops at the smallest legal centre instead of flipping the artwork.

The resize is evaluated from the original source each time. It keeps the top-left anchor and current placement scale: corner patches only translate, the edges stretch along one axis, and the centre changes along both. The panel replaces the object's existing warp; it does not edit the source file nor create new layers. Undo restores the prior placement. The normal layer-effects pipeline runs on the new shape.

PhotoCraft stores this as a piecewise-affine split warp and recovers the panel values when opening a saved PhotoCraft document. A linked file retains its path; updating same-size linked art uses the existing link refresh workflow. If the dimensions of the linked source change, re-enter the margins and apply the resize again. The browser is best tested with embedded artwork; desktop paths depend on the host filesystem. Nine-Slice Resize currently refuses rotated, flipped, perspective and masked objects rather than guessing how their borders should behave.

Nine-slice drag covers axis-aligned scaling of a single, unmasked smart object outside clipping groups; the other transform modes keep their existing behavior. The live preview reuses the current layer texture, including baked border artwork. Commit re-renders from the original source and reapplies layer effects. The canvas guide labels report source pixels and do not draw into the document. Standard PSD export uses the editor's existing smart-object warp pipeline; Photoshop interoperability must be checked separately.
