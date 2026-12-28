export class NativeSource {
  requests = 0;
  checkContext() {}
  async fetch() {
    this.requests++;
    await Promise.resolve();
    return 41;
  }
}
