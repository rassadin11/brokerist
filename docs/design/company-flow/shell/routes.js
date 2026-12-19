"use strict";

((root, factory) => {
  const routes = factory();
  if (typeof module === "object" && module.exports) {
    module.exports = routes;
  } else {
    root.BrokeristRoutes = routes;
  }
})(globalThis, () => {
  const catalog = Object.freeze([
    {
      id: "A1", ticker: "ORION", kind: "share", issuerId: "issuer-1",
      name: "Орион",
      title: "Орион — Северная энергетическая и промышленная компания",
      description: "Обыкновенная акция", modeId: "demo/main",
    },
    {
      id: "A2", ticker: "ORIONP", kind: "share", issuerId: "issuer-1",
      name: "Орион привилегированная", title: "Орион — привилегированная акция",
      description: "Привилегированная акция", modeId: "demo/main",
    },
    {
      id: "B1", ticker: "B1", kind: "bond", issuerId: "issuer-1",
      name: "Орион выпуск 01", title: "Орион · выпуск 01",
      description: "Выпуск эмитента ORION", modeId: "demo/bonds",
    },
    {
      id: "B2", ticker: "B2", kind: "bond", issuerId: "issuer-2",
      name: "Орион выпуск 02", title: "Орион · выпуск 02",
      description: "Другое юридическое лицо", modeId: "demo/bonds",
    },
    {
      id: "B3", ticker: "B3", kind: "bond", issuerId: null,
      name: "Орион выпуск 03", title: "Орион · выпуск 03",
      description: "Связь с эмитентом не подтверждена", modeId: "demo/bonds",
    },
    {
      id: "BTCUSDT", ticker: "BTC/USDT", kind: "crypto", issuerId: null,
      name: "Bitcoin", title: "Bitcoin / Tether",
      description: "Спотовая пара", modeId: "demo-spot/spot",
    },
    {
      id: "ETHUSDT", ticker: "ETH/USDT", kind: "crypto", issuerId: null,
      name: "Ethereum", title: "Ethereum / Tether",
      description: "Спотовая пара", modeId: "demo-spot/spot",
    },
  ].map(Object.freeze));

  const instruments = new Map(catalog.map(instrument => [instrument.id, instrument]));
  const sections = Object.freeze({
    share: Object.freeze(["charts", "company"]),
    bond: Object.freeze(["bonds", "charts"]),
    crypto: Object.freeze(["charts"]),
  });
  const noBonds = Object.freeze([]);

  function normalize(value) {
    return value.trim().replace(/\s+/gu, " ").toLocaleLowerCase("ru");
  }

  function searchInstruments(query, kind = "all") {
    if (typeof query !== "string") return [];
    const search = normalize(query);
    const candidates = kind === "all" ? catalog : catalog.filter(item => item.kind === kind);
    if (!search) return [...candidates];

    const exact = [];
    const partial = [];
    for (const item of candidates) {
      const fields = [item.id, item.ticker, item.name, item.title].map(normalize);
      if (fields.includes(search)) {
        exact.push(item);
      } else if (fields.some(field => field.includes(search))) {
        partial.push(item);
      }
    }
    return exact.length ? exact : partial;
  }

  function relatedBonds(instrumentId) {
    const instrument = instruments.get(instrumentId);
    if (instrument?.kind !== "share" || !instrument.issuerId) return noBonds;
    return Object.freeze(catalog.filter(item => (
      item.kind === "bond" && item.issuerId === instrument.issuerId
    )));
  }

  function createRouter({ initialId = "A1", online = false } = {}) {
    const initial = instruments.get(initialId) ?? catalog[0];
    const listeners = new Set();
    let state;

    function update(instrument, section, online, returnTo) {
      if (state?.instrument === instrument && state.section === section
          && state.online === online && state.returnTo === returnTo) {
        return true;
      }
      state = Object.freeze({
        instrument, section, online, returnTo,
        availableSections: sections[instrument.kind],
        relatedBonds: relatedBonds(instrument.id),
      });
      for (const listener of listeners) listener(state);
      return true;
    }

    update(initial, sections[initial.kind][0], online === true, null);

    return Object.freeze({
      getState: () => state,

      selectInstrument(id) {
        const instrument = instruments.get(id);
        if (!instrument) return false;
        return update(instrument, sections[instrument.kind][0], state.online, null);
      },

      selectSection(section) {
        if (!state.availableSections.includes(section)) return false;
        return update(state.instrument, section, state.online, state.returnTo);
      },

      openRelatedBond(id) {
        const bond = state.relatedBonds.find(item => item.id === id);
        if (!bond) return false;
        const returnTo = Object.freeze({ id: state.instrument.id, section: state.section });
        return update(bond, "bonds", state.online, returnTo);
      },

      goBack() {
        if (!state.returnTo) return false;
        const { id, section } = state.returnTo;
        return update(instruments.get(id), section, state.online, null);
      },

      setOnline(online) {
        if (typeof online !== "boolean") return false;
        return update(state.instrument, state.section, online, state.returnTo);
      },

      subscribe(listener) {
        listeners.add(listener);
        return () => listeners.delete(listener);
      },
    });
  }

  return Object.freeze({ catalog, searchInstruments, relatedBonds, createRouter });
});
