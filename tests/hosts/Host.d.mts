export class NativeView {
  constructor(context: number);
  readonly events: readonly number[];
  dispatch(width: number): void;
  protected layout(width: number): void;
  protected resize(width: number): void;
}
