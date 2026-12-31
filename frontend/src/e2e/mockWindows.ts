export function getCurrentWindow() {
  return {
    label: 'main',
    startDragging: async () => {},
    onMoved: async () => () => {},
    onCloseRequested: async () => () => {},
    listen: async () => () => {},
    close: async () => {},
  }
}

export function getAllWindows() {
  return []
}

export function getCurrentWebview() {
  return {
    label: 'main',
    onDragDropEvent: async () => () => {},
  }
}
