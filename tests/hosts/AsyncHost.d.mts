export class NativeSource {
  readonly requests: number;
  checkContext(): void;
  fetch(): Promise<number>;
}
