"use strict";

((root) => {
  // Предрассчитанные примеры из docs/purchase.md и docs/flows.md.
  const examples = new Map([
    ["10000", {
      quantity: 10, clean: 9700, accrued: 100, commission: 20, total: 9820, remainder: 180,
      positions: [null, 500, 500, 10000],
      flows: { coupons: 1000, principal: 10000, total: 11000, profit: 1180 },
    }],
    ["999", {
      quantity: 0, clean: 0, accrued: 0, commission: 0, total: 0, remainder: 999,
      positions: [null, null, null, null],
      error: "Бюджета не хватает на один лот с комиссией.",
    }],
  ]);

  const schedule = [
    { date: "2027-01-10", label: "Купон до расчётов", amount: 50 },
    { date: "2027-07-10", label: "Купон", amount: 50, canBeUnknown: true },
    { date: "2028-01-10", label: "Купон", amount: 50 },
    { date: "2028-01-10", label: "Погашение", amount: 1000 },
  ];

  const amountFormat = new Intl.NumberFormat("ru-RU", {
    style: "currency", currency: "RUB", maximumFractionDigits: 0,
  });
  const dateFormat = new Intl.DateTimeFormat("ru-RU", {
    timeZone: "UTC", day: "2-digit", month: "2-digit", year: "numeric",
  });
  const rub = amount => amountFormat.format(amount);
  const date = value => `<time datetime="${value}">${dateFormat.format(new Date(value))}</time>`;
  const line = (label, value) => `<div><dt>${label}</dt><dd>${value}</dd></div>`;
  const amounts = (label, amount) => line(label, rub(amount));

  function renderPurchase(example) {
    return `
      <section class="bonds-panel bonds-purchase broker-card" aria-labelledby="bonds-purchase">
        <h2 id="bonds-purchase">Покупка</h2>
        <dl class="bonds-amounts">
          ${line("Количество бумаг", example.quantity)}
          ${amounts("Чистая стоимость", example.clean)}
          ${amounts("НКД", example.accrued)}
          ${amounts("Комиссия", example.commission)}
          ${amounts("Всего затрат", example.total)}
          ${amounts("Остаток бюджета", example.remainder)}
        </dl>
      </section>`;
  }

  function renderOutcome(flows, reason) {
    return `
      <section class="bonds-panel bonds-outcome broker-card" aria-labelledby="bonds-outcome">
        <h2 id="bonds-outcome">Результат до погашения</h2>
        ${flows ? `
          <dl class="bonds-profit">
            <dt>Прибыль за срок до налогов</dt>
            <dd>+${rub(flows.profit)}</dd>
          </dl>
          <dl class="bonds-amounts">
            ${amounts("Купоны", flows.coupons)}
            ${amounts("Возврат номинала", flows.principal)}
            ${amounts("Всего поступлений", flows.total)}
          </dl>
          <p class="bonds-note broker-muted">При выплатах по графику.</p>
        ` : `<p class="bonds-unavailable">Точный итог недоступен</p><p class="broker-muted">${reason}</p>`}
      </section>`;
  }

  function renderSchedule(example, missingCoupon) {
    const rows = schedule.map((event, index) => {
      const unknown = missingCoupon && event.canBeUnknown;
      const position = example.positions[index];
      return `
        <tr>
          <th scope="row"><span class="bonds-event">${date(event.date)}<span>${event.label}</span></span></th>
          <td>${unknown ? "Неизвестно" : rub(event.amount)}</td>
          <td>${unknown || position === null ? "—" : rub(position)}</td>
        </tr>`;
    }).join("");

    return `
      <section class="bonds-calendar broker-card" aria-labelledby="bonds-calendar">
        <header><h2 id="bonds-calendar">Календарь выплат</h2>
          <p class="broker-muted">Купон до даты расчётов покупателю не причитается.</p>
        </header>
        <table class="bonds-table broker-table" aria-labelledby="bonds-calendar">
          <thead>
            <tr><th scope="col">Дата и событие</th>
              <th scope="col">На бумагу</th><th scope="col">Покупателю</th></tr>
          </thead>
          <tbody>${rows}</tbody>
        </table>
      </section>`;
  }

  function bindCalculator(form, result, status) {
    function update() {
      const example = examples.get(form.elements.budget.value);
      if (!example) {
        result.replaceChildren();
        status.textContent = "Выберите один из доступных бюджетов.";
        return;
      }

      const missingCoupon = form.elements.missingCoupon.checked;
      const reason = example.error || (missingCoupon ? "Неизвестна сумма купона на 10.07.2027." : "");
      const flows = reason ? null : example.flows;
      result.innerHTML = `
        <div class="bonds-results-grid">
          ${renderPurchase(example)}
          ${renderOutcome(flows, reason)}
        </div>
        ${renderSchedule(example, missingCoupon)}`;
      status.textContent = flows
        ? `Количество бумаг — ${example.quantity}. Прибыль до налогов — ${rub(flows.profit)}.`
        : reason;
    }

    form.addEventListener("change", update);
    update();
  }

  function mount(outlet, { instrument }) {
    if (instrument.id !== "B1") {
      outlet.innerHTML = `
        <section class="bonds bonds-panel broker-card">
          <h2>Условия и расчёт</h2>
          <p class="broker-muted">Для этого выпуска нет демонстрационных данных.</p>
        </section>`;
      return;
    }

    outlet.innerHTML = `
      <div class="bonds">
        <section class="bonds-panel broker-card" aria-labelledby="bonds-terms">
          <div class="bonds-heading">
            <h2 id="bonds-terms">Условия выпуска</h2>
            <p class="broker-muted">Демо-данные · расчёты ${date("2027-01-11")}</p>
          </div>
          <p class="bonds-description broker-muted">Фиксированный купон, без амортизации и оферты.
            Погашение ${date("2028-01-10")}.</p>
          <dl class="bonds-terms">
            ${amounts("Номинал", 1000)}
            ${line("Чистая цена", `97 % · ${rub(970)}`)}
            ${amounts("НКД на бумагу", 10)}
            ${amounts("С НКД на бумагу", 980)}
            ${line("Размер лота", "1 бумага")}
            ${amounts("Комиссия за покупку", 20)}
          </dl>
        </section>
        <form class="bonds-controls broker-card">
          <fieldset>
            <legend>Доступные бюджеты</legend>
            <div class="bonds-choices">
              ${[...examples.keys()].map((budget, index) => `
                <label class="broker-button">
                  <input type="radio" name="budget" value="${budget}"${index === 0 ? " checked" : ""}>
                  ${rub(Number(budget))}
                </label>`).join("")}
            </div>
          </fieldset>
          <label class="bonds-coupon">
            <input type="checkbox" name="missingCoupon">
            Купон 10.07.2027 неизвестен
          </label>
        </form>
        <p class="sr-only" role="status" data-bonds-status></p>
        <div class="bonds-results" data-bonds-result></div>
      </div>`;

    bindCalculator(
      outlet.querySelector(".bonds-controls"),
      outlet.querySelector("[data-bonds-result]"),
      outlet.querySelector("[data-bonds-status]"),
    );
  }

  if (typeof module === "object" && module.exports) {
    module.exports = { mount };
    return;
  }

  const stylesheet = document.createElement("link");
  stylesheet.rel = "stylesheet";
  stylesheet.href = new URL("view.css", document.currentScript.src);
  document.head.append(stylesheet);
  root.BrokeristShell.registerSection("bonds", mount);
})(globalThis);
