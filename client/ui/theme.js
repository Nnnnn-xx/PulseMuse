(function () {
  const darkQuery = window.matchMedia("(prefers-color-scheme: dark)");
  let preference = "system";

  function normalize(theme) {
    return ["light", "dark", "system"].includes(theme) ? theme : "system";
  }

  function apply(theme) {
    preference = normalize(theme);
    const resolved =
      preference === "dark" || (preference === "system" && darkQuery.matches)
        ? "dark"
        : "light";
    document.documentElement.dataset.theme = resolved;
    return preference;
  }

  function current() {
    return preference;
  }

  function onChange(callback) {
    darkQuery.addEventListener("change", () => {
      if (preference === "system") {
        apply("system");
        if (callback) callback();
      }
    });
  }

  window.PulseMuseTheme = { apply, current, onChange, normalize };
})();
