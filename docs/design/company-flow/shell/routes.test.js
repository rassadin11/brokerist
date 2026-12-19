"use strict";

const assert = require("node:assert/strict");
const test = require("node:test");
const { catalog, createRouter, relatedBonds, searchInstruments } = require("./routes.js");

const ids = result => result.map(item => item.id);

test("тикер, короткое и полное название открывают одну акцию", () => {
  const fullName = "Орион — Северная энергетическая и промышленная компания";
  const router = createRouter({ initialId: "ETHUSDT" });
  for (const query of [" orion ", "  оРиОн  ", fullName, "Северная энергетическая"]) {
    const matches = searchInstruments(query);
    assert.deepEqual(ids(matches), ["A1"]);
    assert.ok(router.selectInstrument(matches[0].id));
    assert.equal(router.getState().instrument, catalog[0]);
  }
  assert.deepEqual(ids(searchInstruments("ORIONP")), ["A2"]);
});

test("выдача учитывает тип, а неизвестные и недопустимые запросы пусты", () => {
  assert.deepEqual(ids(searchInstruments("  ", "bond")), ["B1", "B2", "B3"]);
  assert.deepEqual(ids(searchInstruments("выпуск 0", "bond")), ["B1", "B2", "B3"]);
  assert.deepEqual(ids(searchInstruments("b1", "share")), []);
  assert.deepEqual(ids(searchInstruments("нет такого инструмента")), []);
  assert.deepEqual(ids(searchInstruments("B1", "missing")), []);
  assert.deepEqual(ids(searchInstruments(null)), []);
  assert.deepEqual(ids(searchInstruments("<img src=x>")), []);
});

test("прямой выбор B1 сохраняет точный идентификатор и не создаёт возврат", () => {
  const found = searchInstruments("b1", "bond");
  const router = createRouter();
  assert.deepEqual(ids(found), ["B1"]);
  assert.ok(router.selectInstrument(found[0].id));
  const state = router.getState();
  assert.equal(state.instrument, found[0]);
  assert.equal(state.instrument.id, "B1");
  assert.equal(state.section, "bonds");
  assert.equal(state.returnTo, null);
  assert.equal(router.goBack(), false);
  assert.equal(createRouter({ initialId: "B1" }).getState().instrument, found[0]);
});

test("от обоих классов можно открыть только B1 и вернуться в исходный раздел", () => {
  const direct = createRouter({ initialId: "B1" }).getState().instrument;
  for (const id of ["A1", "A2"]) {
    const router = createRouter({ initialId: id, online: true });
    assert.ok(router.selectSection("company"));
    assert.deepEqual(ids(relatedBonds(id)), ["B1"]);
    assert.equal(router.openRelatedBond("B2"), false);
    assert.equal(router.openRelatedBond("B3"), false);
    assert.ok(router.openRelatedBond("B1"));
    assert.equal(router.getState().instrument, direct);
    assert.equal(router.getState().online, true);
    assert.deepEqual(router.getState().returnTo, { id, section: "company" });
    assert.ok(router.selectSection("charts"));
    assert.ok(router.setOnline(false));
    assert.ok(router.goBack());
    assert.equal(router.getState().instrument.id, id);
    assert.equal(router.getState().section, "company");
    assert.equal(router.getState().online, false);
    assert.equal(router.goBack(), false);
  }
  assert.deepEqual(relatedBonds("нет такого инструмента"), []);
});

test("прямой повторный выбор выпуска сбрасывает возврат", () => {
  const router = createRouter();
  assert.ok(router.openRelatedBond("B1"));
  assert.ok(router.selectInstrument("B1"));
  assert.equal(router.getState().returnTo, null);
  assert.equal(router.goBack(), false);
});

test("криптопары отделены от эмитентов и доступны только в графике", () => {
  const router = createRouter();
  for (const [query, id] of [["btc/usdt", "BTCUSDT"], ["Ethereum", "ETHUSDT"]]) {
    const found = searchInstruments(query, "crypto");
    assert.deepEqual(ids(found), [id]);
    assert.ok(router.selectInstrument(id));
    assert.deepEqual(router.getState().availableSections, ["charts"]);
    assert.deepEqual(router.getState().relatedBonds, []);
    assert.equal(router.selectSection("bonds"), false);
    assert.equal(router.openRelatedBond("B1"), false);
  }
});

test("неприменимые события сохраняют снимок, подписка уведомляет о смене состояния", () => {
  const router = createRouter({ initialId: "нет такого инструмента" });
  const first = router.getState();
  assert.equal(first.instrument.id, "A1");
  assert.ok(Object.isFrozen(first));
  assert.ok(Object.isFrozen(first.instrument));
  assert.ok(Object.isFrozen(first.relatedBonds));

  const notifications = [];
  const unsubscribe = router.subscribe(state => notifications.push(state));
  assert.equal(router.selectInstrument("a1"), false);
  assert.equal(router.selectInstrument("missing"), false);
  assert.equal(router.selectSection("bonds"), false);
  assert.equal(router.setOnline("true"), false);
  assert.ok(router.setOnline(false));
  assert.equal(router.getState(), first);

  assert.ok(router.setOnline(true));
  assert.deepEqual(notifications, [router.getState()]);
  assert.equal(router.getState().instrument, first.instrument);
  assert.equal(router.getState().section, first.section);
  unsubscribe();
  assert.ok(router.selectInstrument("B2"));
  assert.equal(notifications.length, 1);
});
