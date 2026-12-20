"use strict";

((root) => {
  const intervals = Object.freeze(["1h", "4h", "1d", "1w", "1M"]);
  const snapshot = "2025-02-18T12:25:00Z";
  const fixtures = new Map([
    ["A1", { kind: "share", mode: "demo/main", price: 92340.6, step: 332.58 }],
    ["A2", { kind: "share", mode: "demo/main", price: 884.8, step: 3.8 }],
    ["B1", { kind: "bond", mode: "demo/bonds", price: 97.25, step: 0.18 }],
    ["BTCUSDT", { kind: "crypto", mode: "demo-spot/spot", price: 96283.4, step: 290, volume: "BTC" }],
    ["ETHUSDT", { kind: "crypto", mode: "demo-spot/spot", price: 2716.8, step: 12, volume: "ETH" }],
  ]);
  const sessions = {
    morning: { label: "Утренняя сессия", start: 7, end: 10 },
    main: { label: "Основная сессия", start: 10, end: 18 },
    evening: { label: "Вечерняя сессия", start: 18, end: 22 },
    weekend: { label: "Торги выходного дня", start: 10, end: 18 },
    all: { label: "Все сессии" },
    continuous: { label: "Круглосуточные торги" },
  };

  function moscow(date, hour) {
    return Date.parse(`${date}T${String(hour).padStart(2, "0")}:00:00+03:00`);
  }

  function exchangeHours(interval) {
    const hours = interval === "1h" ? 1 : 4;
    const windows = [
      ["2025-02-16", "weekend", hours === 1 ? 17 : 14],
      ["2025-02-17", "main", hours === 1 ? 16 : 14],
      ["2025-02-17", "evening", hours === 1 ? 19 : 18],
      ["2025-02-18", "morning", 7],
      ["2025-02-18", "main", 10],
    ];

    return windows.flatMap(([date, session, firstHour]) => {
      const periods = [];
      const { end } = sessions[session];
      for (let hour = firstHour; hour < end; hour += hours) {
        const start = moscow(date, hour);
        if (start > Date.parse(snapshot)) break;
        periods.push({ start, end: moscow(date, Math.min(end, hour + hours)), session });
      }
      return periods;
    });
  }

  // Границы вымышленного торгового режима заданы готовыми парами дат.
  const exchangeDates = {
    "1d": [
      "05", "06", "07", "08", "09", "10", "11", "12", "13", "14", "15", "16", "17", "18",
    ].map(day => [`2025-02-${day}`, `2025-02-${day}`]),
    "1w": [
      ["2024-12-30", "2025-01-05"], ["2025-01-06", "2025-01-12"],
      ["2025-01-13", "2025-01-19"], ["2025-01-20", "2025-01-26"],
      ["2025-01-27", "2025-02-02"], ["2025-02-03", "2025-02-09"],
      ["2025-02-10", "2025-02-16"], ["2025-02-17", "2025-02-23"],
    ],
    "1M": [
      ["2024-09-01", "2024-09-30"], ["2024-10-01", "2024-10-31"],
      ["2024-11-01", "2024-11-30"], ["2024-12-01", "2024-12-31"],
      ["2025-01-01", "2025-01-31"], ["2025-02-01", "2025-02-28"],
    ],
  };

  function exchangePeriods(interval) {
    const dates = exchangeDates[interval];
    if (!dates) return exchangeHours(interval);
    const isWeekend = date => [0, 6].includes(new Date(date).getUTCDay());
    return dates.map(([first, last]) => ({
      start: moscow(first, isWeekend(first) ? 10 : 7),
      end: moscow(last, isWeekend(last) ? 18 : 22),
      session: "all",
    }));
  }

  function cryptoPeriods(interval) {
    const current = Date.parse({
      "1h": "2025-02-18T12:00Z", "4h": "2025-02-18T12:00Z", "1d": "2025-02-18T00:00Z",
      "1w": "2025-02-17T00:00Z", "1M": "2025-02-01T00:00Z",
    }[interval]);
    const step = { "1h": 1, "4h": 4, "1d": 24, "1w": 168 }[interval] * 3_600_000;
    const boundary = offset => interval === "1M" ? Date.UTC(2025, 1 + offset, 1) : current + offset * step;
    return Array.from({ length: 14 }, (_, index) => ({
      start: boundary(index - 13), end: boundary(index - 12), session: "continuous",
    }));
  }

  const shapes = [
    [-7, -5, -6.5, -3.5, -1.7, -2.6, 0.6, 1.8, 0.4, 3.3, 2.4, 4.9, 3.86, 0],
    [5.2, 4, 6.5, 5.3, 1.6, 2.8, -1.4, 0.8, -2.3, -4.1, -3.2, 0.7, -1.8, 0],
    [-12, -9.5, -7, -8.7, -6, -7.5, -3.5, -1, -1.7, 1, 0.5, 2, 2.4, 0],
  ];

  function candlesFor(instrumentId, fixture, interval, periods) {
    const shape = shapes[(intervals.indexOf(interval) + (instrumentId === "BTCUSDT" ? 1 : 0)) % shapes.length];
    const scale = 1 + intervals.indexOf(interval) / 4;
    const price = delta => Number((fixture.price + delta * fixture.step * scale).toFixed(2));
    return periods.map((period, index) => {
      const offset = index - periods.length;
      const close = shape.at(offset) ?? shape[0] - 1;
      const open = (shape.at(offset - 1) ?? close - 1) + (index % 2 ? 0.38 : -0.5);
      const volume = 37 + (index * 47 + periods.length * 11) % 92;
      return Object.freeze({
        ...period,
        open: price(open), high: price(Math.max(open, close) + 0.9 + (index % 3) * 0.36),
        low: price(Math.min(open, close) - 0.8 - (index % 4) * 0.23), close: price(close),
        volume: fixture.volume ? Number((volume / 9 + index * 0.001234).toFixed(6)) : volume * 132,
        status: index === periods.length - 1 ? "open" : "closed",
      });
    });
  }

  // Значения полной доходности заданы напрямую, по одному для каждой готовой точки.
  const returns = {
    A1: {
      "1h": [0, 0.8, 0.4, 1.2, 1.9, 2.2, 1.8, 2.5, 3.3, 3.1, 3.6, 3.5, 4.2, 3.9, 3.4],
      "4h": [0, 1.2, 0.8, 1.4, 2.8, 4.2],
      "1d": [0, 0.7, 0.3, 1.2, 2.4, 1.8, 3.2, 4.7, 3.9, 6.3, 5.1, 7.4, 6.2, 4.85],
      "1w": [0, -0.8, 1.7, 3.4, 5.1, 4.8, 7.2, 6.3],
      "1M": [0, 4.1, 3.3, 6.2, 8.5, 7.9],
    },
    A2: {
      "1h": [0, -0.4, 0.1, 0.6, 0.2, 1.1, 1.5, 0.8, 1.6, 2.2, 2.5, 1.9, 2.3, 3.1, 2.8],
      "4h": [0, 0.8, 0.2, 1.1, 1.4, 1.8],
      "1d": [0, -1.1, 0.2, 0.8, 0.4, 1.5, 1.8, 1.6, 2.3, 4.4, 4.1, 5.2, 5.5, 4.7],
      "1w": [0, 0.5, 2.1, 3.2, 1.6, 3.8, 4.6, 4.1],
      "1M": [0, 1.2, 0.9, 3.5, 4.8, 5.7],
    },
  };
  const rows = new Map();
  for (const [instrumentId, fixture] of fixtures) {
    for (const interval of intervals) {
      if (instrumentId === "B1" && interval === "1M") continue;
      const periods = fixture.volume ? cryptoPeriods(interval) : exchangePeriods(interval);
      const candles = candlesFor(instrumentId, fixture, interval, periods);
      rows.set(`${instrumentId}/${interval}`, { candles, income: returns[instrumentId]?.[interval] });
    }
  }

  function selectSeries({ instrument, interval, mode = "price", includeExtended = true } = {}) {
    const fixture = fixtures.get(instrument?.id);
    const row = rows.get(`${instrument?.id}/${interval}`);
    if (!intervals.includes(interval) || !["price", "return"].includes(mode) ||
        typeof includeExtended !== "boolean" || (mode === "return" && instrument?.kind !== "share")) {
      return { status: "invalid" };
    }
    if (!row || fixture.kind !== instrument.kind || fixture.mode !== instrument.modeId) {
      return { status: "missing" };
    }

    const mainOnly = !fixture.volume && !includeExtended;
    if (mainOnly && row.candles[0].session === "all") {
      return { status: "sessions-unavailable" };
    }
    const points = mode === "price" ? row.candles : row.candles.map((candle, index) => ({
      start: candle.start, end: candle.end, session: candle.session, volume: candle.volume,
      status: candle.status, value: row.income[index],
    }));
    return {
      status: "ready",
      source: fixture.volume ? "Демо-спот" : "Демо-биржа",
      receivedAt: snapshot,
      timeZone: fixture.volume ? "UTC" : "Europe/Moscow",
      timeLabel: fixture.volume ? "UTC" : "МСК",
      priceUnit: mode === "return" || fixture.kind === "bond" ? "%" : fixture.volume ? "USDT" : "₽",
      priceUnitLabel: mode === "return" ? "%" : fixture.kind === "bond" ? "% от номинала"
        : fixture.volume ? `USDT за 1 ${fixture.volume}` : "₽ за бумагу",
      volumeUnit: fixture.volume ?? "шт.",
      points: points.filter(point => !mainOnly || point.session === "main"),
    };
  }

  if (typeof module === "object" && module.exports) {
    module.exports = { intervals, selectSeries };
    return;
  }

  const stylesheet = document.createElement("link");
  stylesheet.rel = "stylesheet";
  stylesheet.href = new URL("view.css", document.currentScript.src);
  document.head.append(stylesheet);
  root.BrokeristShell.registerSection("charts", mount);

  const number = new Intl.NumberFormat("ru-RU", { maximumFractionDigits: 6 });
  const priceNumber = new Intl.NumberFormat("ru-RU", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
  const dates = new Map();
  for (const timeZone of ["UTC", "Europe/Moscow"]) {
    dates.set(timeZone, {
      full: new Intl.DateTimeFormat("ru-RU", {
        timeZone, dateStyle: "short", timeStyle: "short",
      }),
      day: new Intl.DateTimeFormat("ru-RU", { timeZone, day: "numeric", month: "short" }),
      hour: new Intl.DateTimeFormat("ru-RU", { timeZone, hour: "2-digit", minute: "2-digit" }),
    });
  }

  function quote(value, unit) {
    return `${priceNumber.format(value)}${unit === "%" ? "%" : ` ${unit}`}`;
  }

  function signed(value) {
    const formatted = priceNumber.format(Math.abs(value));
    return `${value > 0 ? "+" : value < 0 ? "−" : ""}${formatted}`;
  }

  function draw(canvas, series, selection, interval, mode) {
    const { width, height } = canvas.getBoundingClientRect();
    const scale = window.devicePixelRatio || 1;
    canvas.width = Math.round(width * scale);
    canvas.height = Math.round(height * scale);
    const ctx = canvas.getContext("2d");
    ctx.scale(scale, scale);

    const points = series.points;
    const isReturn = mode === "return";
    const style = getComputedStyle(canvas);
    const muted = style.getPropertyValue("--muted");
    const accent = style.getPropertyValue("--accent");
    const grid = style.getPropertyValue("--line");
    const gain = style.getPropertyValue("--chart-gain");
    const loss = style.getPropertyValue("--chart-loss");
    const top = 23;
    const priceBottom = height - 108;
    const volumeBottom = height - 29;
    const left = 13;
    ctx.font = `550 11px ${style.fontFamily}`;

    const lows = points.map(point => isReturn ? point.value : point.low);
    const highs = points.map(point => isReturn ? point.value : point.high);
    const low = Math.min(...lows);
    const high = Math.max(...highs);
    const roughStep = (high - low || 1) / 4;
    const magnitude = 10 ** Math.floor(Math.log10(roughStep));
    const step = [1, 2, 2.5, 5, 10].find(factor => factor * magnitude >= roughStep) * magnitude;
    const bottomValue = Math.floor(low / step) * step;
    const divisions = Math.max(1, Math.ceil(high / step) - Math.floor(low / step));
    const ticks = Array.from({ length: divisions + 1 }, (_, index) => {
      const decimal = priceNumber.format(bottomValue + step * index);
      return series.priceUnit === "%" ? `${decimal}%` : decimal;
    });
    const axisWidth = Math.max(...ticks.map(tick => ctx.measureText(tick).width)) + 21;
    const right = width - axisWidth;
    const spacing = (right - left) / points.length;
    const x = index => left + spacing * (index + 0.5);
    const y = value => priceBottom - (value - bottomValue) / (step * divisions) * (priceBottom - top);
    const maxVolume = Math.max(1, ...points.map(point => point.volume));

    function line(x1, y1, x2, y2, color) {
      ctx.strokeStyle = color;
      ctx.beginPath();
      ctx.moveTo(x1, y1);
      ctx.lineTo(x2, y2);
      ctx.stroke();
    }

    ctx.fillStyle = style.getPropertyValue("--chart-selection");
    ctx.fillRect(x(selection) - spacing / 2, top - 7, spacing, volumeBottom - top + 7);
    ctx.fillStyle = muted;
    ctx.textBaseline = "middle";
    for (const [index, tick] of ticks.entries()) {
      const guide = y(bottomValue + index * step);
      line(left, guide, right, guide, grid);
      ctx.fillText(tick, right + 8, guide);
    }
    line(left, volumeBottom, right, volumeBottom, grid);
    ctx.font = `600 10px ${style.fontFamily}`;
    ctx.fillText(`Объём · ${series.volumeUnit}`, left + 6, priceBottom + 18);

    const bodyWidth = Math.min(20, spacing * 0.56);
    if (isReturn) {
      ctx.strokeStyle = accent;
      ctx.lineWidth = 2;
      ctx.beginPath();
      for (const [index, point] of points.entries()) {
        if (index === 0) ctx.moveTo(x(index), y(point.value));
        else ctx.lineTo(x(index), y(point.value));
      }
      ctx.stroke();
      ctx.lineWidth = 1;
    }
    for (const [index, point] of points.entries()) {
      const center = x(index);
      const volumeHeight = point.volume / maxVolume * 47;
      const color = isReturn ? accent : point.close >= point.open ? gain : loss;
      ctx.globalAlpha = 0.38;
      ctx.fillStyle = color;
      ctx.fillRect(center - bodyWidth / 2, volumeBottom - volumeHeight, bodyWidth, volumeHeight);
      ctx.globalAlpha = 1;
      if (!isReturn) {
        line(center, y(point.high), center, y(point.low), color);
        const bodyTop = Math.min(y(point.open), y(point.close));
        const bodyHeight = Math.max(2, Math.abs(y(point.open) - y(point.close)));
        if (point.close >= point.open) {
          ctx.fillStyle = style.getPropertyValue("--chart-plot");
          ctx.fillRect(center - bodyWidth / 2, bodyTop, bodyWidth, bodyHeight);
          ctx.strokeStyle = color;
          ctx.strokeRect(center - bodyWidth / 2, bodyTop, bodyWidth, bodyHeight);
        } else {
          ctx.fillRect(center - bodyWidth / 2, bodyTop, bodyWidth, bodyHeight);
        }
      }
      if (point.status === "open" || index === selection) {
        const level = y(isReturn ? point.value : point.high) - (isReturn ? 0 : 7);
        ctx.beginPath();
        ctx.arc(center, level, point.status === "open" ? 4 : 3, 0, 2 * Math.PI);
        ctx.fillStyle = style.getPropertyValue("--chart-plot");
        ctx.fill();
        ctx.strokeStyle = point.status === "open" ? accent : muted;
        ctx.stroke();
      }
    }

    const intraday = interval === "1h" || interval === "4h";
    const formatter = dates.get(series.timeZone)[intraday ? "hour" : "day"];
    const labelCount = Math.min(points.length, width < 440 ? 3 : 5);
    ctx.fillStyle = muted;
    ctx.textAlign = "center";
    for (let label = 0; label < labelCount; label++) {
      const index = Math.round(label * (points.length - 1) / Math.max(1, labelCount - 1));
      const text = formatter.format(points[index].start);
      const halfWidth = ctx.measureText(text).width / 2;
      ctx.fillText(text, Math.max(left + halfWidth, Math.min(right - halfWidth, x(index))), height - 13);
    }
    ctx.textAlign = "right";
    ctx.fillText(series.timeLabel, width - 8, height - 13);
    return { left, spacing };
  }

  function mount(outlet, { instrument, online }) {
    const crypto = instrument.kind === "crypto";
    const share = instrument.kind === "share";
    outlet.innerHTML = `
      <section class="broker-card chart-card" aria-labelledby="market-heading">
        <header class="chart-header">
          <div>
            <h2 id="market-heading">Динамика цены</h2>
            <div class="chart-quote" data-chart-quote>
              <strong data-chart-value></strong><span data-chart-change></span>
            </div>
            <p class="chart-unit broker-muted" data-chart-unit></p>
          </div>
          <div class="chart-source">
            <p class="chart-connection" role="status" data-chart-network></p>
            <p class="broker-muted" data-chart-source></p>
          </div>
        </header>
        <div class="chart-toolbar">
          <div class="chart-controls" role="group" aria-label="Режим графика" data-chart-modes>
            <button type="button" class="broker-button" data-chart-mode="price">Цена</button>
            <button type="button" class="broker-button" data-chart-mode="return">Полная доходность</button>
          </div>
          <div class="chart-controls chart-intervals" role="group" aria-label="Интервал">
            ${intervals.map(interval => `<button type="button" class="broker-button"
              data-chart-interval="${interval}">${interval}</button>`).join("")}
          </div>
          <label class="chart-sessions" data-chart-sessions>
            <input type="checkbox" checked> Дополнительные сессии
          </label>
        </div>
        <div class="chart-empty" data-chart-empty hidden role="status">
          <strong></strong><p class="broker-muted"></p>
        </div>
        <div data-chart-data>
          <div class="chart-legend broker-muted">
            <span data-chart-legend></span>
            <span class="chart-open-key" data-chart-open-key>Текущий период не завершён</span>
          </div>
          <p id="market-chart-help" class="sr-only">Стрелки влево и вправо выбирают соседнюю точку.
            Home и End переходят к первой и последней точке.</p>
          <canvas class="chart-plot" tabindex="0" aria-label="Выбор точки графика"
                  aria-describedby="market-chart-help"></canvas>
          <div class="chart-inspector" aria-live="polite" aria-atomic="true">
            <div class="chart-point-header">
              <strong data-chart-time></strong>
              <span class="chart-point-state" data-chart-state></span>
            </div>
            <p class="broker-muted" data-chart-period></p>
            <dl class="chart-metrics" data-chart-metrics></dl>
          </div>
        </div>
      </section>`;

    const find = selector => outlet.querySelector(selector);
    const modeButtons = [...outlet.querySelectorAll("[data-chart-mode]")];
    const intervalButtons = [...outlet.querySelectorAll("[data-chart-interval]")];
    const sessionInput = find("[data-chart-sessions] input");
    const canvas = find("canvas");
    const data = find("[data-chart-data]");
    const empty = find("[data-chart-empty]");
    let interval = "1d";
    let mode = "price";
    let index = 0;
    let series;
    let layout;
    find("[data-chart-modes]").hidden = !share;
    find("[data-chart-sessions]").hidden = crypto;

    function redraw() {
      if (!data.hidden) layout = draw(canvas, series, index, interval, mode);
    }

    function inspect() {
      const point = series.points[index];
      const date = dates.get(series.timeZone).full;
      find("[data-chart-time]").textContent = `${date.format(point.start)} ${series.timeLabel}`;
      const state = find("[data-chart-state]");
      state.textContent = point.status === "open" ? "Не завершена" : "Завершена";
      state.dataset.open = String(point.status === "open");
      find("[data-chart-period]").textContent =
        `До ${date.format(point.end)} ${series.timeLabel} · ${sessions[point.session].label}`;
      const prices = mode === "return" ? [["Доходность", point.value]] : [
        ["Открытие", point.open], ["Максимум", point.high],
        ["Минимум", point.low], ["Закрытие", point.close],
      ];
      const metrics = prices.map(([label, value]) => [label, quote(value, series.priceUnit)]);
      metrics.push(["Объём", `${number.format(point.volume)} ${series.volumeUnit}`]);
      find("[data-chart-metrics]").replaceChildren(...metrics.map(([label, value]) => {
        const metric = document.createElement("div");
        const term = document.createElement("dt");
        const detail = document.createElement("dd");
        term.textContent = label;
        detail.textContent = value;
        metric.append(term, detail);
        return metric;
      }));
      redraw();
    }

    function showNetwork() {
      const status = find("[data-chart-network]");
      status.dataset.online = String(online);
      status.textContent = online ? "Сеть доступна · имитация"
        : series.status === "ready" ? "Без сети · сохранённая копия" : "Без сети";
    }

    function render() {
      series = selectSeries({ instrument, interval, mode, includeExtended: sessionInput.checked });
      const ready = series.status === "ready";
      data.hidden = !ready;
      empty.hidden = ready;
      find("[data-chart-quote]").hidden = !ready;
      find("h2").textContent = mode === "return" ? "Полная доходность" : "Динамика цены";
      for (const button of modeButtons) {
        button.setAttribute("aria-pressed", String(button.dataset.chartMode === mode));
      }
      for (const button of intervalButtons) {
        button.setAttribute("aria-pressed", String(button.dataset.chartInterval === interval));
      }
      showNetwork();
      if (!ready) {
        const unavailable = series.status === "sessions-unavailable";
        empty.querySelector("strong").textContent = unavailable ? "Основная сессия недоступна" : "Нет истории";
        empty.querySelector("p").textContent = unavailable
          ? `Свечи ${interval} объединяют все сессии. Отдельный ряд основной сессии отсутствует. Включите дополнительные сессии.`
          : `Для ${instrument.ticker} · ${interval} локальных наблюдений нет.`;
        find("[data-chart-unit]").textContent = interval;
        find("[data-chart-source]").textContent = "";
        return;
      }

      index = series.points.length - 1;
      const last = series.points.at(-1);
      const previous = series.points.at(-2);
      const value = mode === "return" ? last.value : last.close;
      const delta = mode === "return" ? last.value - previous.value : 100 * (last.close / previous.close - 1);
      find("[data-chart-value]").textContent = quote(value, series.priceUnit);
      const change = find("[data-chart-change]");
      change.textContent = `${signed(delta)}${mode === "return" ? " п. п." : "%"}`;
      change.dataset.loss = String(delta < 0);
      change.title = "Изменение к предыдущей точке";
      find("[data-chart-unit]").textContent = `${interval} · ${series.priceUnitLabel}`;
      const received = dates.get(series.timeZone).full.format(new Date(series.receivedAt));
      find("[data-chart-source]").textContent = `${series.source} · получено ${received} ${series.timeLabel}`;
      find("[data-chart-legend]").textContent = mode === "return"
        ? "Готовый ряд с дивидендами · %"
        : `Цена · ${series.priceUnitLabel}`;
      find("[data-chart-open-key]").hidden = !series.points.some(point => point.status === "open");
      inspect();
    }

    function selectPoint(next) {
      const clamped = Math.max(0, Math.min(series.points.length - 1, next));
      if (clamped === index) return;
      index = clamped;
      inspect();
    }

    for (const button of modeButtons) {
      button.addEventListener("click", () => { mode = button.dataset.chartMode; render(); });
    }
    for (const button of intervalButtons) {
      button.addEventListener("click", () => { interval = button.dataset.chartInterval; render(); });
    }
    sessionInput.addEventListener("change", render);
    canvas.addEventListener("click", event => {
      const offset = event.clientX - canvas.getBoundingClientRect().left;
      selectPoint(Math.floor((offset - layout.left) / layout.spacing));
    });
    canvas.addEventListener("keydown", event => {
      const positions = { ArrowLeft: index - 1, ArrowRight: index + 1, Home: 0, End: series.points.length - 1 };
      if (!Object.hasOwn(positions, event.key)) return;
      event.preventDefault();
      selectPoint(positions[event.key]);
    });

    render();
    const observer = new ResizeObserver(redraw);
    observer.observe(canvas);
    let active = true;
    document.fonts.ready.then(() => { if (active) redraw(); });
    return {
      setOnline(value) { online = value; showNetwork(); },
      destroy() { active = false; observer.disconnect(); },
    };
  }
})(globalThis);
