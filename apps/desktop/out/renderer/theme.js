const darkQuery = window.matchMedia("(prefers-color-scheme: dark)");

function applyTheme() {
  document.documentElement.classList.toggle("dark", darkQuery.matches);
}

applyTheme();
darkQuery.addEventListener("change", applyTheme);
