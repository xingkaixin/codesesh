/**
 * Offsets for a vertically stacked list whose items are measured as they render.
 *
 * A plain prefix array has to be rebuilt from the first changed item, so one
 * resize costs O(N) and a frame of V resizes costs O(V·N). A Fenwick tree keeps
 * every update and lookup at O(log N), which is what makes a 10k transcript
 * usable while heights are still settling.
 */
export class HeightIndex {
  private _count: number;
  private capacity: number;
  /** Item extent including the gap that follows it; the last item has no gap. */
  private sizes: Float64Array;
  private measured: Uint8Array;
  /** Fenwick tree over `sizes`, 1-indexed. */
  private tree: Float64Array;

  constructor(
    count: number,
    private readonly estimate: number,
    private readonly gap: number,
  ) {
    this._count = count;
    this.capacity = Math.max(16, count);
    this.sizes = new Float64Array(this.capacity);
    this.measured = new Uint8Array(this.capacity);
    this.tree = new Float64Array(this.capacity + 1);
    for (let index = 0; index < count; index += 1) {
      this.sizes[index] = this.extentOf(estimate, index);
    }
    this.buildTree();
  }

  get count(): number {
    return this._count;
  }

  /** Appends `addedCount` unmeasured items at the tail in O(addedCount) amortized time. */
  append(addedCount: number): void {
    if (addedCount <= 0) return;
    const oldCount = this._count;
    const nextCount = oldCount + addedCount;

    if (nextCount > this.capacity) {
      const nextCapacity = Math.max(nextCount, this.capacity * 2);
      const nextSizes = new Float64Array(nextCapacity);
      const nextMeasured = new Uint8Array(nextCapacity);
      nextSizes.set(this.sizes.subarray(0, oldCount));
      nextMeasured.set(this.measured.subarray(0, oldCount));
      if (oldCount > 0 && this.gap !== 0) {
        nextSizes[oldCount - 1]! += this.gap;
      }
      this._count = nextCount;
      this.capacity = nextCapacity;
      this.sizes = nextSizes;
      this.measured = nextMeasured;
      this.tree = new Float64Array(nextCapacity + 1);
      for (let i = oldCount; i < nextCount; i += 1) {
        this.sizes[i] = this.extentOf(this.estimate, i);
      }
      this.buildTree();
      return;
    }

    this._count = nextCount;
    if (oldCount > 0 && this.gap !== 0) {
      this.sizes[oldCount - 1]! += this.gap;
      this.addToTree(oldCount - 1, this.gap);
    }
    for (let i = oldCount; i < nextCount; i += 1) {
      const extent = this.extentOf(this.estimate, i);
      this.sizes[i] = extent;
      this.measured[i] = 0;
      const node = i + 1;
      let sum = extent;
      let child = node - 1;
      const stop = node - (node & -node);
      while (child > stop) {
        sum += this.tree[child]!;
        child -= child & -child;
      }
      this.tree[node] = sum;
    }
  }

  /** Measured height of an item, or the estimate while it is unmeasured. */
  heightAt(index: number): number {
    if (index < 0 || index >= this._count) return 0;
    return this.sizes[index]! - this.gapAfter(index);
  }

  /** Records a height. Returns false when it does not move the layout. */
  setHeight(index: number, height: number): boolean {
    if (index < 0 || index >= this._count) return false;
    if (!Number.isFinite(height) || height <= 0) return false;

    const rounded = Math.ceil(height);
    if (this.measured[index] === 1 && Math.abs(this.heightAt(index) - rounded) <= 1) return false;

    const next = this.extentOf(rounded, index);
    const delta = next - this.sizes[index]!;
    this.sizes[index] = next;
    this.measured[index] = 1;
    if (delta !== 0) this.addToTree(index, delta);
    return true;
  }

  /** Offset of an item's top edge. */
  startAt(index: number): number {
    return this.prefixSum(Math.max(0, Math.min(index, this._count)));
  }

  /** Offset of an item's bottom edge, excluding the gap after it. */
  endAt(index: number): number {
    return this.startAt(index) + this.heightAt(index);
  }

  get totalSize(): number {
    return this.prefixSum(this._count);
  }

  /** First item whose bottom edge is at or past `offset`. */
  firstEndAfter(offset: number): number {
    let low = 0;
    let high = this._count;
    while (low < high) {
      const mid = (low + high) >> 1;
      if (this.endAt(mid) < offset) low = mid + 1;
      else high = mid;
    }
    return low;
  }

  /** First item whose top edge is past `offset`. */
  firstStartAfter(offset: number): number {
    let low = 0;
    let high = this._count;
    while (low < high) {
      const mid = (low + high) >> 1;
      if (this.startAt(mid) <= offset) low = mid + 1;
      else high = mid;
    }
    return low;
  }

  private gapAfter(index: number): number {
    return index === this._count - 1 ? 0 : this.gap;
  }

  private extentOf(height: number, index: number): number {
    return height + this.gapAfter(index);
  }

  private buildTree(): void {
    for (let index = 0; index < this._count; index += 1) {
      const node = index + 1;
      this.tree[node]! += this.sizes[index]!;
      const parent = node + (node & -node);
      if (parent <= this._count) this.tree[parent]! += this.tree[node]!;
    }
  }

  private addToTree(index: number, delta: number): void {
    for (let node = index + 1; node <= this._count; node += node & -node) {
      this.tree[node]! += delta;
    }
  }

  /** Sum of the first `count` extents. */
  private prefixSum(count: number): number {
    let total = 0;
    for (let node = count; node > 0; node -= node & -node) {
      total += this.tree[node]!;
    }
    return total;
  }
}
