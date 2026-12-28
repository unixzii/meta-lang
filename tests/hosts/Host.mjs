export class NativeView {
  constructor(context) { this.events = [context]; }
  dispatch(width) { this.layout(width); }
  layout(width) { this.events.push(width); }
  resize(width) { this.events.push(width); }
}

export class NativeButton {
  setOnClick(handler) { this.onClick = handler; }
  click() { this.onClick?.(); }
}
