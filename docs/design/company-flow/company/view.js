"use strict";

((root) => {
  const fullCutoff = "2026-03-20";
  const earlyCutoff = "2026-03-19";
  const metrics = new Map([
    ["revenue", "Выручка"],
    ["profit", "Чистая прибыль"],
  ]);
  const periods = [
    { year: 2023, published: "2024-03-20", revenue: [100, 0], profit: [10, 0] },
    { year: 2024, published: "2025-03-20", revenue: [120, 20], profit: [8, -20] },
    { year: 2025, published: "2026-03-20", revenue: [150, 50], profit: [12, 20] },
  ];
  const shareClasses = new Map([
    ["A1", { label: "Обыкновенная акция", dividend: 3, stages: ["Рекомендовано", "Утверждено", "Выплачено"] }],
    ["A2", { label: "Привилегированная акция", dividend: 5, stages: ["Выплачено"] }],
  ]);
  const modes = new Map([
    ["amount", { label: "В млн ₽", ticks: [150, 100, 50, 0], index: 0 }],
    ["percent", { label: "В %", ticks: [60, 40, 20, 0, -20, -40], index: 1 }],
  ]);
  const number = new Intl.NumberFormat("ru-RU", { maximumFractionDigits: 2 });

  function calendarDate(isoDate) {
    return isoDate.split("-").reverse().join(".");
  }

  function signed(value) {
    if (value === 0) return "0";
    return (value > 0 ? "+" : "−") + number.format(Math.abs(value));
  }

  function formatPoint(value, mode) {
    if (value === null) return "—";
    return mode === "amount" ? number.format(value) + " млн ₽" : signed(value) + "%";
  }

  function companySnapshot(instrument, cutoff = fullCutoff) {
    const share = shareClasses.get(instrument?.id);
    if (!share || instrument.kind !== "share" || instrument.issuerId !== "issuer-1") return null;
    if (cutoff !== earlyCutoff && cutoff !== fullCutoff) {
      throw new RangeError("Неизвестный срез отчётности");
    }

    return {
      cutoff,
      share,
      periods: periods.map(row => {
        if (row.published <= cutoff) return row;
        return { year: row.year, published: null, revenue: [null, null], profit: [null, null] };
      }),
    };
  }

  function explainPoint(snapshot, index, metric, mode) {
    const current = snapshot.periods[index];
    if (!current || !metrics.has(metric) || !modes.has(mode)) {
      throw new RangeError("Неизвестная точка отчётности");
    }

    const base = snapshot.periods[0];
    const amount = current[metric][0];
    const value = current[metric][modes.get(mode).index];
    const title = metrics.get(metric) + " · " + current.year;
    if (amount === null) {
      return {
        title,
        value,
        note: "Отчётность за " + current.year + " год отсутствует на " + calendarDate(snapshot.cutoff) + ".",
        current: null,
        base: mode === "percent" ? base : null,
        formula: null,
      };
    }

    if (mode === "amount") {
      return {
        title,
        value,
        note: "Сумма за 01.01." + current.year + " — 31.12." + current.year + ".",
        current,
        base: null,
        formula: number.format(amount) + " × 1 000 000 ₽ = " + number.format(amount * 1_000_000) + " ₽",
      };
    }

    const baseAmount = base[metric][0];
    return {
      title,
      value,
      note: "База сравнения — первый год ряда, " + base.year + ": " + formatPoint(baseAmount, "amount") + ".",
      current,
      base,
      formula: "(" + number.format(amount) + " − " + number.format(baseAmount) + ") × 100 / " +
        number.format(baseAmount) + " = " + formatPoint(value, "percent"),
    };
  }

  function mountCompany(outlet, context) {
    const document = outlet.ownerDocument;
    function element(tag, className, content) {
      const node = document.createElement(tag);
      if (className) node.className = className;
      if (content !== undefined) node.textContent = content;
      return node;
    }

    function button(label, className = "broker-button") {
      const node = element("button", className, label);
      node.type = "button";
      return node;
    }

    let snapshot = companySnapshot(context.instrument);
    const panel = element("div", "company-flow");
    outlet.append(panel);
    if (!snapshot) {
      const missing = element("section", "broker-card company-card");
      missing.append(element("h2", "", "Финансы и дивиденды"),
        element("p", "broker-muted", "Для этого инструмента нет учебных данных."));
      panel.append(missing);
      return;
    }

    const finance = element("section", "broker-card company-card company-finance");
    const header = element("header", "company-header");
    const heading = element("div");
    heading.append(element("h2", "", "Финансовая динамика"),
      element("p", "broker-muted", "2023–2025 · МСФО, консолидированная отчётность · Учебные данные"));
    const chatButton = button("Проанализировать");
    chatButton.setAttribute("aria-expanded", "false");
    chatButton.setAttribute("aria-controls", "company-chat-position");
    chatButton.dataset.variant = "soft";
    header.append(heading, chatButton);

    const chat = element("aside", "company-chat");
    chat.id = "company-chat-position";
    chat.hidden = true;
    chat.append(element("h3", "", "Место для чата"),
      element("p", "broker-muted", "Предполагаемая панель анализа для " + context.instrument.ticker + "."));
    chatButton.addEventListener("click", () => {
      chat.hidden = !chat.hidden;
      chatButton.setAttribute("aria-expanded", String(!chat.hidden));
    });

    let mode = "amount";
    let selectedIndex = snapshot.periods.length - 1;
    let selectedMetric = "revenue";
    const controls = element("div", "company-controls");
    const toggle = element("div", "company-mode");
    toggle.setAttribute("role", "group");
    toggle.setAttribute("aria-label", "Единицы графика");
    const modeButtons = [...modes].map(([key, { label }]) => {
      const control = button(label);
      control.dataset.mode = key;
      control.addEventListener("click", () => {
        mode = key;
        update();
      });
      return control;
    });
    toggle.append(...modeButtons);
    const cutoffLabel = element("label", "company-cutoff", "Отчётность на");
    const cutoff = element("select", "broker-field");
    for (const date of [fullCutoff, earlyCutoff]) {
      const option = element("option", "", calendarDate(date));
      option.value = date;
      cutoff.append(option);
    }
    cutoff.value = snapshot.cutoff;
    cutoff.addEventListener("change", () => {
      snapshot = companySnapshot(context.instrument, cutoff.value);
      update();
    });
    cutoffLabel.append(cutoff);
    controls.append(toggle, cutoffLabel);

    const summary = element("dl", "company-summary");
    summary.setAttribute("aria-label", "Показатели выбранного года");
    const summaries = [...metrics].map(([metric, label]) => {
      const pair = element("div", "company-metric company-" + metric);
      const value = element("dd");
      pair.append(element("dt", "", label), value);
      summary.append(pair);
      return { value, metric };
    });

    const figure = element("div", "company-figure");
    const chart = element("div", "company-plot");
    chart.setAttribute("role", "group");
    chart.setAttribute("aria-label", "Точки финансового графика");
    const grid = element("div", "company-grid");
    grid.setAttribute("aria-hidden", "true");
    const groups = element("div", "company-groups");
    const years = element("div", "company-years");
    years.setAttribute("aria-hidden", "true");
    const points = snapshot.periods.flatMap(({ year }, index) => {
      const group = element("div", "company-bars");
      groups.append(group);
      years.append(element("span", "", String(year)));
      return [...metrics].map(([metric, label]) => {
        const control = button("", "company-point company-" + metric);
        const bar = element("span", "company-bar");
        control.append(bar);
        control.addEventListener("click", () => {
          selectedIndex = index;
          selectedMetric = metric;
          updateSelection();
        });
        group.append(control);
        return { control, bar, index, metric, label, year };
      });
    });
    chart.append(grid, groups);
    figure.append(chart, years);

    const explanation = element("div", "company-explanation");
    const explanationText = element("div", "company-explanation-text");
    explanationText.setAttribute("aria-live", "polite");
    const pointTitle = element("h3");
    const pointValue = element("strong", "company-point-value");
    const note = element("p", "broker-muted");
    const formula = element("p", "company-formula");
    const provenance = element("ul", "company-provenance");
    explanationText.append(pointTitle, pointValue, note, formula, provenance);
    explanation.append(explanationText);
    const financeBody = element("div", "company-finance-body");
    const chartBody = element("div", "company-chart");
    chartBody.append(summary, figure);
    financeBody.append(chartBody, explanation);
    finance.append(header, chat, controls, financeBody);
    panel.append(finance);

    function publication(row, prefix) {
      const entry = element("li");
      const metricKey = selectedMetric === "profit" ? "NetIncome" : "Revenue";
      entry.append(element("strong", "", prefix + " · " + row.year + "-v1"),
        element("span", "", "Публикация " + calendarDate(row.published) + " · строка «" +
          metricKey + ", " + row.year + "», текущая колонка"),
        element("span", "company-reference", "https://example.invalid/" + row.year + ".pdf"));
      return entry;
    }

    function updateSelection() {
      const selectedRow = snapshot.periods[selectedIndex];
      for (const { control, index, metric } of points) {
        control.setAttribute("aria-pressed", String(index === selectedIndex && metric === selectedMetric));
      }
      for (const { value, metric } of summaries) {
        value.textContent = formatPoint(selectedRow[metric][modes.get(mode).index], mode);
      }
      summary.setAttribute("aria-label", "Показатели за " + selectedRow.year + " год");

      const details = explainPoint(snapshot, selectedIndex, selectedMetric, mode);
      pointTitle.textContent = details.title;
      pointValue.textContent = formatPoint(details.value, mode);
      note.textContent = details.note;
      formula.hidden = details.formula === null;
      formula.textContent = details.formula ?? "";
      const entries = [];
      if (details.current) entries.push(publication(details.current, "Отчёт о прибылях и убытках"));
      if (details.base) entries.push(publication(details.base, "Базовый отчёт"));
      provenance.replaceChildren(...entries);
    }

    function update() {
      for (const control of modeButtons) {
        control.setAttribute("aria-pressed", String(control.dataset.mode === mode));
      }

      const { ticks, index: valueIndex } = modes.get(mode);
      const minimum = ticks.at(-1);
      const scale = value => (ticks[0] - value) * 100 / (ticks[0] - minimum);
      grid.replaceChildren(...ticks.map(tick => {
        const label = mode === "amount" ? String(tick) : signed(tick) + "%";
        const line = element("div", tick === 0 ? "company-tick company-zero" : "company-tick");
        line.append(element("span", "", label));
        line.style.top = scale(tick) + "%";
        return line;
      }));
      for (const { bar, control, index, metric, label, year } of points) {
        const value = snapshot.periods[index][metric][valueIndex];
        const zero = scale(0);
        const position = value === null ? zero : scale(value);
        bar.style.top = Math.min(zero, position) + "%";
        bar.style.height = Math.abs(zero - position) + "%";
        control.classList.toggle("company-gap", value === null);
        const name = label + ", " + year + ": " +
          (value === null ? "отчётность отсутствует" : formatPoint(value, mode));
        control.setAttribute("aria-label", name);
        control.title = name;
      }
      updateSelection();
    }

    const lower = element("div", "company-lower");
    const dividends = element("section", "broker-card company-card");
    dividends.append(element("h2", "", "Дивиденды"),
      element("p", "broker-muted company-class", context.instrument.ticker + " · " + snapshot.share.label));

    const stages = element("ul", "company-dividends");
    for (const stage of snapshot.share.stages) {
      const row = element("li");
      const paid = stage === "Выплачено";
      const caption = element("div");
      caption.append(element("strong", "", stage),
        element("span", "broker-muted", paid ? "18.06.2025 · Номинальные держатели" : "Дата сообщения неизвестна"));
      row.append(caption, element("span", "company-dividend-value", snapshot.share.dividend + " ₽ / акция"));
      stages.append(row);
    }
    dividends.append(stages, element("p", "broker-muted company-dividend-dates",
      "Дата реестра 10.06.2025 · Срок выплаты до 30.06.2025"));

    const bonds = element("section", "broker-card company-card");
    bonds.append(element("h2", "", "Связанные облигации"));
    const links = element("ul", "company-bonds");
    for (const bond of context.relatedBonds) {
      const item = element("li");
      const link = button("", "broker-button company-bond");
      link.dataset.bond = bond.id;
      const linkTitle = element("span");
      linkTitle.append(element("strong", "", bond.id),
        element("span", "broker-muted", bond.title));
      const arrow = element("span", "", "→");
      arrow.setAttribute("aria-hidden", "true");
      link.append(linkTitle, arrow);
      link.addEventListener("click", () => context.openRelatedBond(bond.id));
      item.append(link);
      links.append(item);
    }
    if (context.relatedBonds.length) {
      bonds.append(links);
    } else {
      bonds.append(element("p", "broker-muted company-class", "Подтверждённых выпусков нет."));
    }
    lower.append(dividends, bonds);
    panel.append(lower);
    update();
  }

  if (typeof module === "object" && module.exports) {
    module.exports = { companySnapshot, explainPoint, mountCompany };
  } else {
    const style = root.document.createElement("link");
    style.rel = "stylesheet";
    style.href = new URL("view.css", root.document.currentScript.src).href;
    root.document.head.append(style);
    root.BrokeristShell.registerSection("company", mountCompany);
  }
})(globalThis);
