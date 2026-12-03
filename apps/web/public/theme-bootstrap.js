// Runs before first paint so the pre-hydration shell and Safari chrome use persisted UI preferences.
(() => {
  let theme = "system";
  let sidebarCollapsed = false;
  try {
    const raw = window.localStorage.getItem("codesesh.ui-preferences");
    if (raw) {
      const envelope = JSON.parse(raw);
      if (envelope?.version === 1) {
        const stored = envelope.state?.theme;
        if (stored === "light" || stored === "dark" || stored === "system") theme = stored;
        if (envelope.state?.sidebarCollapsed === true) sidebarCollapsed = true;
      }
    }
  } catch {
    theme = "system";
    sidebarCollapsed = false;
  }

  const prefersDark = window.matchMedia?.("(prefers-color-scheme: dark)").matches ?? false;
  const isDark = theme === "dark" || (theme === "system" && prefersDark);
  const root = document.documentElement;
  root.classList.toggle("dark", isDark);
  root.style.colorScheme = isDark ? "dark" : "light";
  if (sidebarCollapsed) root.dataset.sidebarCollapsed = "true";
  else delete root.dataset.sidebarCollapsed;

  // Keep Safari/Android browser chrome matched when the user overrides the OS color scheme.
  const themeColor = isDark ? "#111113" : "#f9f8f5";
  const metas = document.querySelectorAll('meta[name="theme-color"]');
  if (metas.length > 0) {
    metas.forEach((meta) => {
      if (theme !== "system") meta.setAttribute("content", themeColor);
    });
  }
})();
