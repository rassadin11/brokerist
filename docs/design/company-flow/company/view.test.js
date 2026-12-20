"use strict";

const assert = require("node:assert/strict");
const test = require("node:test");
const { catalog, createRouter } = require("../shell/routes.js");
const { companySnapshot, explainPoint, mountCompany } = require("./view.js");

const instrument = id => catalog.find(entry => entry.id === id);

function testOutlet() {
  const document = { createElement: tag => new Element(tag) };
  class Element {
    constructor(tag) {
      this.tag = tag;
      this.children = [];
      this.attributes = new Map();
      this.listeners = new Map();
      this.classList = { toggle() {} };
      this.dataset = {};
      this.style = {};
      this.ownerDocument = document;
      this.hidden = false;
      this.textContent = "";
    }

    append(...children) { this.children.push(...children); }
    replaceChildren(...children) { this.children = children; }
    setAttribute(name, value) { this.attributes.set(name, value); }
    addEventListener(event, handler) { this.listeners.set(event, handler); }
    fire(event) { this.listeners.get(event)(); }
    find(predicate) {
      if (predicate(this)) return this;
      return this.children.map(node => node.find(predicate)).find(Boolean);
    }

    get text() { return [this.textContent, ...this.children.map(node => node.text)].join(" "); }
  }
  return document.createElement("div");
}

test("срез T016 хранит суммы и проценты обеих метрик по возрастанию года", () => {
  for (const id of ["A1", "A2"]) {
    const { periods } = companySnapshot(instrument(id));
    assert.deepEqual(periods.map(row => [row.year, row.revenue, row.profit]), [
      [2023, [100, 0], [10, 0]],
      [2024, [120, 20], [8, -20]],
      [2025, [150, 50], [12, 20]],
    ]);
  }
});

test("процент объясняется через первую точку того же ряда, сумма показывает масштаб", () => {
  const snapshot = companySnapshot(instrument("A1"));
  const revenue = explainPoint(snapshot, 2, "revenue", "percent");
  assert.equal(revenue.base.year, 2023);
  assert.equal(revenue.current.published, "2026-03-20");
  assert.equal(revenue.formula, "(150 − 100) × 100 / 100 = +50%");
  assert.equal(explainPoint(snapshot, 2, "profit", "percent").formula, "(12 − 10) × 100 / 10 = +20%");
  assert.equal(explainPoint(snapshot, 1, "profit", "percent").value, -20);

  const amount = explainPoint(snapshot, 2, "profit", "amount");
  assert.equal(amount.base, null);
  assert.equal(amount.value, 12);
  assert.match(amount.formula, /12\s000\s000 ₽$/);
});

test("неопубликованный год остаётся в ряду с отсутствующими значениями", () => {
  const snapshot = companySnapshot(instrument("A1"), "2026-03-19");
  for (const mode of ["amount", "percent"]) {
    const point = explainPoint(snapshot, 2, "profit", mode);
    assert.equal(point.value, null);
    assert.equal(point.current, null);
    assert.equal(point.formula, null);
    assert.match(point.note, /отсутствует на 19\.03\.2026/);
  }
  assert.equal(explainPoint(snapshot, 1, "revenue", "percent").value, 20);
  assert.throws(() => explainPoint(snapshot, 3, "revenue", "percent"), RangeError);
  assert.throws(() => explainPoint(snapshot, 1, "unknown", "percent"), RangeError);
  assert.throws(() => explainPoint(snapshot, 1, "profit", "unknown"), RangeError);
  assert.throws(() => companySnapshot(instrument("A1"), "2026-02-20"), RangeError);
});

test("переключатели обновляют значения, объяснение и пропуск в представлении", () => {
  const router = createRouter({ initialId: "A1" });
  const outlet = testOutlet();
  mountCompany(outlet, router.getState());
  assert.match(outlet.text, /150 млн ₽/);
  assert.match(outlet.text, /12 млн ₽/);
  outlet.find(node => node.dataset.mode === "percent").fire("click");
  assert.match(outlet.text, /\+50%/);
  assert.match(outlet.text, /\+20%/);
  const profit = outlet.find(node => node.title === "Чистая прибыль, 2025: +20%");
  profit.fire("click");
  assert.equal(profit.attributes.get("aria-pressed"), "true");
  assert.match(outlet.text, /Чистая прибыль · 2025.*\(12 − 10\)/s);
  const cutoff = outlet.find(node => node.tag === "select");
  cutoff.value = "2026-03-19";
  cutoff.fire("change");
  assert.equal(profit.title, "Чистая прибыль, 2025: отчётность отсутствует");
  assert.match(outlet.text, /Отчётность за 2025 год отсутствует/);
  assert.doesNotMatch(outlet.text, /2025-v1/);

  const analyze = outlet.find(node => node.textContent === "Проанализировать");
  const chat = outlet.find(node => node.id === "company-chat-position");
  assert.equal(chat.hidden, true);
  analyze.fire("click");
  assert.equal(chat.hidden, false);
  assert.equal(analyze.attributes.get("aria-expanded"), "true");
  analyze.fire("click");
  assert.equal(chat.hidden, true);
});

test("A1 и A2 показывают разные выплаты и открывают только B1", () => {
  for (const [id, dividend] of [["A1", 3], ["A2", 5]]) {
    const router = createRouter({ initialId: id });
    assert.equal(router.selectSection("company"), true);
    const outlet = testOutlet();
    mountCompany(outlet, {
      ...router.getState(),
      openRelatedBond: bondId => router.openRelatedBond(bondId),
    });

    assert.match(outlet.text, new RegExp("Выплачено.*" + dividend + " ₽ / акция"));
    assert.doesNotMatch(outlet.text, new RegExp((dividend === 3 ? 5 : 3) + " ₽ / акция"));
    assert.equal(Boolean(outlet.find(node => node.textContent === "Рекомендовано")), id === "A1");
    assert.equal(Boolean(outlet.find(node => node.textContent === "Утверждено")), id === "A1");
    assert.doesNotMatch(outlet.text, /B2|B3/);
    const bond = outlet.find(node => node.dataset.bond === "B1");
    bond.fire("click");
    assert.equal(router.getState().instrument.id, "B1");
    assert.equal(router.openRelatedBond("B2"), false);
    assert.equal(router.goBack(), true);
    assert.equal(router.getState().instrument.id, id);
    assert.equal(router.getState().section, "company");
  }
});

test("для неизвестных инструментов отчётность, выплаты и переходы отсутствуют", () => {
  for (const entry of [undefined, instrument("B1"), instrument("BTCUSDT"),
    { ...instrument("A1"), id: "unknown" }, { ...instrument("A1"), issuerId: "issuer-2" }]) {
    const outlet = testOutlet();
    mountCompany(outlet, { instrument: entry, relatedBonds: [] });
    assert.equal(companySnapshot(entry), null);
    assert.match(outlet.text, /нет учебных данных/);
    assert.doesNotMatch(outlet.text, /₽|B1/);
  }
});
