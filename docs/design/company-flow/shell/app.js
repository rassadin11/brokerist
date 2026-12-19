"use strict";

((root) => {
  const sectionViews = new Map();
  const labels = {
    charts: { tab: "Цена", heading: "Динамика цены", missing: "График пока не подключён" },
    company: {
      tab: "Финансы и дивиденды",
      heading: "Финансы и дивиденды",
      missing: "Финансы и дивиденды пока не подключены",
    },
    bonds: {
      tab: "Параметры выпуска",
      heading: "Условия и расчёт",
      missing: "Калькулятор выпуска пока не подключён",
    },
  };
  const kindLabels = { share: "Акция", bond: "Облигация", crypto: "Криптовалюта" };

  function registerSection(section, mount) {
    if (!Object.hasOwn(labels, section) || typeof mount !== "function") {
      throw new TypeError("Ожидается имя раздела и функция подключения");
    }
    if (sectionViews.has(section)) {
      throw new Error(`Раздел ${section} уже зарегистрирован`);
    }
    sectionViews.set(section, mount);
  }

  function mount(container, options) {
    const { createRouter, searchInstruments } = root.BrokeristRoutes;
    const router = createRouter(options);
    container.classList.add("brokerist");
    container.innerHTML = `
      <header class="topbar">
        <div class="topbar-inner">
          <div class="brand">
            <span class="brand-mark" aria-hidden="true"><i></i><i></i><i></i></span>
            <span>Brokerist</span>
          </div>
          <div class="topbar-status">
            <span class="prototype-label">Автономный прототип</span>
            <button type="button" class="broker-button network" data-network
                    aria-label="Имитация доступности сети" aria-pressed="false">
              <span class="network-dot" aria-hidden="true"></span><span data-network-label></span>
            </button>
          </div>
        </div>
      </header>
      <div class="workspace">
        <aside class="catalog" aria-labelledby="catalog-title">
          <h2 id="catalog-title">Инструменты</h2>
          <label class="sr-only" for="catalog-query">Тикер или название</label>
          <div class="search-wrap">
            <span class="search-icon" aria-hidden="true"></span>
            <input id="catalog-query" class="broker-field" type="search" autocomplete="off"
                   spellcheck="false" placeholder="Тикер или название">
          </div>
          <div class="filters" role="group" aria-label="Тип инструмента">
            <button type="button" class="broker-button" data-kind="all" aria-pressed="true">Все</button>
            <button type="button" class="broker-button" data-kind="share" aria-pressed="false">Акции</button>
            <button type="button" class="broker-button" data-kind="bond" aria-pressed="false">Облигации</button>
            <button type="button" class="broker-button" data-kind="crypto" aria-pressed="false">Крипто</button>
          </div>
          <p class="catalog-summary" data-summary role="status"></p>
          <ul class="catalog-list" data-results aria-label="Результаты поиска"></ul>
          <div class="catalog-footer"><span aria-hidden="true"></span>Учебный каталог</div>
        </aside>
        <main class="instrument" data-instrument>
          <button type="button" class="broker-button return" data-back hidden>← Назад к акции</button>
          <header class="instrument-header">
            <div class="instrument-identity">
              <div class="instrument-meta"><span data-ticker></span><span data-type></span></div>
              <h1 tabindex="-1" data-title></h1>
              <p class="instrument-description" data-description></p>
            </div>
            <div class="quote" data-quote hidden>
              <div class="quote-label">Учебная котировка</div>
              <div class="quote-price">92 340,60 ₽</div>
              <div class="quote-change">−1,28%</div>
              <div class="quote-source">Локальный пример · 15:40 МСК</div>
            </div>
          </header>
          <nav class="sections" aria-label="Разделы инструмента" data-tabs></nav>
          <div data-section></div>
          <section class="linked broker-card" data-linked hidden aria-labelledby="linked-title">
            <div>
              <h2 id="linked-title">Связанные облигации</h2>
              <p class="broker-muted">Выпуски того же эмитента</p>
            </div>
            <ul data-linked-list></ul>
          </section>
        </main>
      </div>`;

    const element = selector => container.querySelector(selector);
    const query = element("#catalog-query");
    const filters = [...container.querySelectorAll("[data-kind]")];
    const results = element("[data-results]");
    const title = element("[data-title]");
    const outlet = element("[data-section]");
    const tabs = element("[data-tabs]");
    const back = element("[data-back]");
    const network = element("[data-network]");
    let kind = "all";
    let matches = [];
    let lastState;
    let mounted;

    function focusTitle() {
      title.focus();
    }

    function selectInstrument(id) {
      if (router.selectInstrument(id)) focusTitle();
    }

    function openRelatedBond(id) {
      const changed = router.openRelatedBond(id);
      if (changed) focusTitle();
      return changed;
    }

    function goBack() {
      const changed = router.goBack();
      if (changed) focusTitle();
      return changed;
    }

    function markSelected() {
      const id = router.getState().instrument.id;
      for (const button of results.querySelectorAll("button")) {
        if (button.dataset.id === id) {
          button.setAttribute("aria-current", "true");
        } else {
          button.removeAttribute("aria-current");
        }
      }
    }

    function renderCatalog() {
      matches = searchInstruments(query.value, kind);
      element("[data-summary]").textContent = matches.length
        ? `Инструментов: ${matches.length}`
        : "Ничего не найдено";

      const rows = matches.map(item => {
        const row = document.createElement("li");
        const button = document.createElement("button");
        button.type = "button";
        button.className = "catalog-row";
        button.dataset.id = item.id;
        button.innerHTML = `
          <span class="row-icon" aria-hidden="true"></span>
          <span class="row-label"><strong></strong><span></span></span>
          <span class="chevron" aria-hidden="true"></span>`;
        button.querySelector(".row-icon").textContent = item.ticker.slice(0, 2);
        button.querySelector("strong").textContent = item.ticker;
        button.querySelector(".row-label > span").textContent = item.name;
        button.addEventListener("click", () => selectInstrument(item.id));
        row.append(button);
        return row;
      });
      results.replaceChildren(...rows);
      markSelected();
    }

    function renderTabs(state) {
      if (state.instrument !== lastState?.instrument) {
        const buttons = state.availableSections.map(section => {
          const button = document.createElement("button");
          button.type = "button";
          button.className = "section-tab";
          button.dataset.target = section;
          button.textContent = labels[section].tab;
          button.addEventListener("click", () => router.selectSection(section));
          return button;
        });
        tabs.replaceChildren(...buttons);
      }
      for (const button of tabs.querySelectorAll("button")) {
        button.setAttribute("aria-pressed", String(button.dataset.target === state.section));
      }
    }

    function renderLinked(state) {
      const linked = element("[data-linked]");
      const links = state.section === "company" && sectionViews.has("company")
        ? []
        : state.relatedBonds;
      linked.hidden = !links.length;
      const rows = links.map(bond => {
        const row = document.createElement("li");
        const button = document.createElement("button");
        button.type = "button";
        button.className = "broker-button linked-button";
        button.dataset.bond = bond.id;
        button.textContent = `${bond.id} · ${bond.title} →`;
        button.addEventListener("click", () => openRelatedBond(bond.id));
        row.append(button);
        return row;
      });
      element("[data-linked-list]").replaceChildren(...rows);
    }

    function renderOutlet(state) {
      mounted?.destroy?.();
      mounted = undefined;
      outlet.replaceChildren();
      outlet.dataset.section = state.section;
      const view = sectionViews.get(state.section);

      if (view) {
        mounted = view(outlet, Object.freeze({
          instrument: state.instrument,
          online: state.online,
          relatedBonds: state.relatedBonds,
          returnTo: state.returnTo,
          openRelatedBond,
          goBack,
        }));
        return;
      }

      outlet.innerHTML = `
        <section class="broker-card placeholder" aria-labelledby="section-heading">
          <header><h2 id="section-heading"></h2><span></span></header>
          <div class="placeholder-body">
            <span class="section-symbol" aria-hidden="true"><i></i><i></i><i></i></span>
            <p></p>
          </div>
        </section>`;
      outlet.querySelector("h2").textContent = labels[state.section].heading;
      outlet.querySelector("header span").textContent = state.instrument.ticker;
      outlet.querySelector(".placeholder-body p").textContent = labels[state.section].missing;
    }

    function renderState(state) {
      if (state.online !== lastState?.online) {
        const label = state.online ? "Сеть доступна" : "Без сети";
        element("[data-network-label]").textContent = label;
        network.setAttribute("aria-pressed", String(state.online));
      }
      const instrumentChanged = state.instrument !== lastState?.instrument;
      if (instrumentChanged) {
        const instrument = state.instrument;
        element("[data-instrument]").dataset.instrument = instrument.id;
        element("[data-ticker]").textContent = instrument.ticker;
        element("[data-type]").textContent = kindLabels[instrument.kind];
        element("[data-description]").textContent = instrument.description;
        element("[data-quote]").hidden = instrument.id !== "A1" || sectionViews.has("charts");
        title.textContent = instrument.title;
        markSelected();
      }
      back.hidden = !state.returnTo;
      if (instrumentChanged || state.section !== lastState?.section
          || state.returnTo !== lastState?.returnTo) {
        renderTabs(state);
        renderOutlet(state);
        renderLinked(state);
      } else if (state.online !== lastState?.online) {
        mounted?.setOnline?.(state.online);
      }
      lastState = state;
    }

    query.addEventListener("input", renderCatalog);
    query.addEventListener("keydown", event => {
      if (event.key === "Enter" && !event.isComposing && matches.length === 1) {
        selectInstrument(matches[0].id);
      }
    });
    for (const button of filters) {
      button.addEventListener("click", () => {
        kind = button.dataset.kind;
        for (const filter of filters) {
          filter.setAttribute("aria-pressed", String(filter === button));
        }
        renderCatalog();
      });
    }
    network.addEventListener("click", () => router.setOnline(!router.getState().online));
    back.addEventListener("click", goBack);
    router.subscribe(renderState);
    renderCatalog();
    renderState(router.getState());
    return router;
  }

  root.BrokeristShell = Object.freeze({ mount, registerSection });
})(globalThis);
