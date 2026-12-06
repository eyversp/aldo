/* Idioma recordado, scroll de la nav sin # en la URL y aparición de bloques. */
(function () {
  var d = document, de = d.documentElement, L = "sitio-lang";
  // Idioma: guarda la elección al pulsar EN/ES; en la portada EN, si antes elegiste ES, te lleva a /es/.
  d.addEventListener("click", function (e) {
    var a = e.target.closest && e.target.closest("[data-lang]");
    if (a) try { localStorage.setItem(L, a.getAttribute("data-lang")); } catch (_) {}
    var g = e.target.closest && e.target.closest("[data-go]");
    if (g) {
      var s = d.getElementById(g.getAttribute("data-go"));
      if (s) { e.preventDefault(); s.scrollIntoView(); }
    }
  });
  try {
    var es = de.getAttribute("data-es");
    var fromHere = d.referrer && d.referrer.indexOf(location.origin) === 0;
    if (es && localStorage.getItem(L) === "es" && !fromHere) location.replace(es);
  } catch (_) {}
  // Aparición al entrar en pantalla (no con reduced-motion).
  if (!("IntersectionObserver" in window) || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  de.classList.add("js");
  var io = new IntersectionObserver(function (es) {
    es.forEach(function (x) { if (x.isIntersecting) { x.target.classList.add("in"); io.unobserve(x.target); } });
  }, { rootMargin: "0px 0px -8% 0px" });
  d.querySelectorAll(".rv").forEach(function (n) { io.observe(n); });
})();
