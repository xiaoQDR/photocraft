# Nine-Slice Transform (Game UI branch)

Select one unrotated, unflipped smart object without a layer mask, smart filter
mask or clipping group. In Properties → Nine-Slice, drag the four lines in
the square to define margins in original source pixels. The shaded corners
show what will keep its size. Check **Enable Nine-Slice**; there is no Apply button.
The setting is per smart object and is saved with the document. While enabled,
releasing a guide saves that edit as one undo step. The editor prevents crossed
guides and changes that would leave no stretchable centre.

Choose **Edit → Nine-Slice Transform** or the same button in Properties.
Drag the frame sides or corners to resize; Enter / Done commits and Esc /
Cancel discards. Ordinary **Ctrl+T** is still ordinary Free Transform. It does
not use the special fixed-corner resize. Turning off the checkbox removes only
the nine-slice warp and returns to ordinary scaling at the same outer size and
position. This change is undoable. No pixel layers are created, and the source
remains an embedded or linked smart object.

PhotoCraft stores the feature as a piecewise smart-object warp. A Photoshop
save/reopen is not a promise that Photoshop implements nine-slice Ctrl+T.
