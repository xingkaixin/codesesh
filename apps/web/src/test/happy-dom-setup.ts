// happy-dom@21.0.4 checks `if (textContent)` in Element.prototype.textContent's
// setter, so assigning numeric `0` (which @solidjs/web does for reactive number
// bindings) clears child nodes instead of setting "0" per the DOM spec.
if (typeof Element !== "undefined") {
  const descriptor = Object.getOwnPropertyDescriptor(Element.prototype, "textContent");
  if (descriptor?.set) {
    const originalSet = descriptor.set;
    Object.defineProperty(Element.prototype, "textContent", {
      ...descriptor,
      set(value: unknown) {
        originalSet.call(this, value === null || value === undefined ? "" : String(value));
      },
    });
  }
}
