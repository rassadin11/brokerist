"use strict";

BrokeristShell.registerSection("company", (outlet, context) => {
  outlet.innerHTML = `
    <section class="broker-card placeholder" aria-labelledby="sample-section">
      <header><h2 id="sample-section">Пример подключения финансов</h2><span></span></header>
      <div class="placeholder-body">
        <p data-preview-network></p>
        <div data-preview-links></div>
      </div>
    </section>`;
  outlet.querySelector("header span").textContent = context.instrument.id;
  const network = outlet.querySelector("[data-preview-network]");
  const links = outlet.querySelector("[data-preview-links]");

  function setOnline(online) {
    network.textContent = online ? "Сеть доступна (имитация)" : "Без сети";
  }

  for (const bond of context.relatedBonds) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "broker-button";
    button.textContent = `Открыть ${bond.id}`;
    button.addEventListener("click", () => context.openRelatedBond(bond.id));
    links.append(button);
  }

  setOnline(context.online);
  return { setOnline };
});
