const morphTimers = new WeakMap<HTMLElement, number>();
const slideTimers = new WeakMap<HTMLElement, number>();

export function prefersReducedMotion(): boolean {
  return (
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}

export function shouldSkipMotion(): boolean {
  return prefersReducedMotion() || (typeof document !== "undefined" && document.hidden);
}

export function morphText(
  el: HTMLElement,
  nextText: string,
  { animate = true, align = "left" }: { animate?: boolean; align?: "left" | "center" } = {},
): void {
  const prevTimer = morphTimers.get(el);
  if (prevTimer !== undefined) {
    window.clearTimeout(prevTimer);
    morphTimers.delete(el);
  }

  let wrap = el.querySelector<HTMLElement>(":scope > .nt-morph-wrap");
  const prev =
    el.dataset.morphValue ??
    wrap?.querySelector<HTMLElement>(".nt-morph-current")?.textContent?.trim() ??
    el.textContent?.trim() ??
    "";

  el.dataset.morphValue = nextText;

  if (!wrap) {
    wrap = document.createElement("span");
    wrap.className = `nt-morph-wrap${align === "center" ? " is-center" : ""}`;
    el.textContent = "";
    el.appendChild(wrap);
  } else {
    wrap.classList.toggle("is-center", align === "center");
  }

  wrap.querySelectorAll(".nt-morph-ghost").forEach((node) => node.remove());

  if (!animate || shouldSkipMotion() || !prev || prev === nextText) {
    wrap.style.transition = "none";
    wrap.style.width = "";
    const cur = document.createElement("span");
    cur.className = "nt-morph-current";
    cur.textContent = nextText;
    wrap.textContent = "";
    wrap.appendChild(cur);
    return;
  }

  const oldWidth = Math.ceil(wrap.getBoundingClientRect().width);

  wrap.style.transition = "none";
  wrap.style.width = "auto";
  const cur = document.createElement("span");
  cur.className = "nt-morph-current";
  cur.textContent = nextText;
  wrap.textContent = "";
  wrap.appendChild(cur);
  const newWidth = Math.ceil(wrap.getBoundingClientRect().width);

  const ghost = document.createElement("span");
  ghost.className = "nt-morph-ghost nt-morph-out";
  ghost.setAttribute("aria-hidden", "true");
  ghost.textContent = prev;
  wrap.appendChild(ghost);

  if (oldWidth > 0 && newWidth > 0 && oldWidth !== newWidth) {
    wrap.style.width = `${oldWidth}px`;
    void wrap.offsetWidth;
    wrap.style.transition = "";
    wrap.style.width = `${newWidth}px`;
  } else {
    wrap.style.width = "";
  }
  cur.classList.add("nt-morph-in");

  const activeWrap = wrap;
  const timer = window.setTimeout(() => {
    ghost.remove();
    cur.classList.remove("nt-morph-in");
    activeWrap.style.transition = "none";
    activeWrap.style.width = "";
    morphTimers.delete(el);
  }, 360);
  morphTimers.set(el, timer);
}

export function slideCount(
  well: HTMLElement,
  nextVal: number,
  direction: number,
  { animate = true }: { animate?: boolean } = {},
): void {
  const next = String(nextVal);
  const prevTimer = slideTimers.get(well);
  if (prevTimer !== undefined) {
    window.clearTimeout(prevTimer);
    slideTimers.delete(well);
  }

  const prev =
    well.dataset.slideValue ??
    well.querySelector<HTMLElement>(".nt-slide-current")?.textContent?.trim() ??
    well.textContent?.trim() ??
    "";

  well.dataset.slideValue = next;
  well.classList.add("nt-slide-well");
  well.querySelectorAll(".nt-slide-ghost").forEach((node) => node.remove());

  if (!animate || shouldSkipMotion() || !prev || prev === next) {
    well.style.transition = "none";
    well.style.width = "";
    const cur = document.createElement("span");
    cur.className = "nt-slide-current";
    cur.textContent = next;
    well.textContent = "";
    well.appendChild(cur);
    return;
  }

  const oldWidth = Math.ceil(well.getBoundingClientRect().width);

  well.style.transition = "none";
  well.style.width = "auto";
  const cur = document.createElement("span");
  cur.className = "nt-slide-current";
  cur.textContent = next;
  well.textContent = "";
  well.appendChild(cur);
  const newWidth = Math.ceil(well.getBoundingClientRect().width);

  const outClass = direction >= 0 ? "nt-slide-out-up" : "nt-slide-out-dn";
  const inClass = direction >= 0 ? "nt-slide-in-up" : "nt-slide-in-dn";

  const ghost = document.createElement("span");
  ghost.className = `nt-slide-ghost ${outClass}`;
  ghost.setAttribute("aria-hidden", "true");
  ghost.textContent = prev;
  well.appendChild(ghost);

  if (oldWidth > 0 && newWidth > 0 && oldWidth !== newWidth) {
    well.style.width = `${oldWidth}px`;
    void well.offsetWidth;
    well.style.transition = "";
    well.style.width = `${newWidth}px`;
  } else {
    well.style.width = "";
  }
  cur.classList.add(inClass);

  const timer = window.setTimeout(() => {
    ghost.remove();
    cur.classList.remove(inClass);
    well.style.transition = "none";
    well.style.width = "";
    slideTimers.delete(well);
  }, 270);
  slideTimers.set(well, timer);
}

export function expoOut(t: number): number {
  return t >= 1 ? 1 : 1 - Math.pow(2, -10 * t);
}
