export default function shortcutFromKeyboardEvent(event) {
  const target = event.target;
  const isEditable = target?.isContentEditable
    || ['INPUT', 'TEXTAREA', 'SELECT'].includes(target?.tagName)
    || target?.closest?.('[contenteditable]:not([contenteditable="false"])');
  if (isEditable || event.isComposing || event.altKey) return null;

  const code = event.code;
  if (event.ctrlKey || event.metaKey) {
    if (event.shiftKey) return null;
    const action = {
      KeyC: 'copy',
      KeyX: 'cut',
      KeyV: 'paste',
      KeyA: 'selectAll',
    }[code];
    return action ? { action, shift: false } : null;
  }
  if (code === 'Delete') return { action: 'delete', shift: Boolean(event.shiftKey) };
  return null;
}
