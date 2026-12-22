/** Whether a menu is open that Escape closes. What floats beside the text of the editor is none. */
export const menuOpen = () => !!document.querySelector(':popover-open:not(.md-float)')
