# Nine-Slice Resize

1. Place a bitmap or layered PSD as an embedded or linked Smart Object and select its image thumbnail.
2. Open the **Properties** panel and expand **Nine-Slice Resize**.
3. Enter the margins measured in the original artwork, then the target width and height in document pixels.
4. Choose **Apply Nine-Slice**. Repeat from the same panel rather than scaling with Free Transform.

The resize is evaluated from the original source each time. It keeps the top-left anchor and current placement scale: corner patches only translate, the edges stretch along one axis, and the centre changes along both. The panel replaces the object's existing warp; it does not edit the source file nor create new layers. Undo restores the prior placement. The normal layer-effects pipeline runs on the new shape.

PhotoCraft stores this as a piecewise-affine split warp and recovers the panel values when opening a saved PhotoCraft document. A linked file retains its path; updating same-size linked art uses the existing link refresh workflow. If the dimensions of the linked source change, re-enter the margins and apply the resize again. The browser is best tested with embedded artwork; desktop paths depend on the host filesystem. Nine-Slice Resize currently refuses rotated, flipped, perspective and masked objects rather than guessing how their borders should behave.

Free Transform keeps its existing semantics. This version does not provide canvas guide handles, a live drag preview, or an independent GPU nine-slice effect. Standard PSD export uses the editor's existing smart-object warp pipeline; Photoshop interoperability must be checked separately.
