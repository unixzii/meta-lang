export class NativeView {
  constructor(context) { this.events = [context]; }
  dispatch(width) { this.layout(width); }
  layout(width) { this.events.push(width); }
  resize(width) { this.events.push(width); }
}
