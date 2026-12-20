"use strict";

const assert = require("node:assert/strict");
const test = require("node:test");
const { catalog } = require("../shell/routes.js");
const { intervals, selectSeries } = require("./view.js");

const instrument = id => catalog.find(entry => entry.id === id);
const series = (id, interval = "1d", options) =>
  selectSeries({ instrument: instrument(id), interval, ...options });

test("интервалы и единицы свечей", () => {
  for (const id of ["A1", "A2", "BTCUSDT", "ETHUSDT"]) {
    const starts = new Set();
    for (const interval of intervals) {
      const row = series(id, interval);
      assert.equal(row.status, "ready");
      const crypto = instrument(id).kind === "crypto";
      assert.equal(row.priceUnit, crypto ? "USDT" : "₽");
      assert.equal(row.volumeUnit, crypto ? id.slice(0, 3) : "шт.");
      assert.equal(row.timeLabel, crypto ? "UTC" : "МСК");
      assert.ok(row.points.length > 1);
      const asOf = Date.parse(row.receivedAt);
      assert.equal(row.points.at(-1).status, "open");
      assert.ok(row.points.at(-1).start <= asOf);
      assert.ok(row.points.at(-1).end > asOf);
      starts.add(row.points.at(-1).start);
      row.points.forEach((point, index) => {
        assert.ok(point.low <= Math.min(point.open, point.close));
        assert.ok(Math.max(point.open, point.close) <= point.high);
        assert.ok(point.start < point.end);
        if (index > 0) assert.ok(row.points[index - 1].end <= point.start);
        if (index < row.points.length - 1) assert.equal(point.status, "closed");
        if (crypto) assert.ok(point.volume > 0);
        else assert.ok(Number.isInteger(point.volume));
      });
    }
    assert.equal(starts.size, instrument(id).kind === "crypto" ? 4 : 5);
  }
  assert.notEqual(series("BTCUSDT").points.at(-1).close, series("ETHUSDT").points.at(-1).close);
  assert.equal(series("B1").priceUnitLabel, "% от номинала");
  assert.equal(series("B1").points.at(-1).close, 97.25);
  assert.equal(series("BTCUSDT").points.at(-1).volume, 7.349375);
});

test("выбор основной сессии сохраняет исходные точки", () => {
  for (const id of ["A1", "B1"]) {
    for (const interval of ["1h", "4h"]) {
      const all = series(id, interval);
      const onlyMain = series(id, interval, { includeExtended: false });
      assert.deepEqual(new Set(all.points.map(point => point.session)),
        new Set(["main", "morning", "evening", "weekend"]));
      assert.deepEqual(onlyMain.points, all.points.filter(point => point.session === "main"));
      assert.notEqual(onlyMain.points.length, all.points.length);
      assert.ok(onlyMain.points.every(point => all.points.includes(point)));
      assert.deepEqual(series(id, interval), all);
    }
  }
  for (const interval of ["1d", "1w", "1M"]) {
    assert.equal(series("A1", interval, { includeExtended: false }).status, "sessions-unavailable");
  }
  assert.deepEqual(series("BTCUSDT", "1h", { includeExtended: false }), series("BTCUSDT", "1h"));
});

test("полная доходность использует отдельные готовые наблюдения", () => {
  for (const id of ["A1", "A2"]) {
    for (const interval of intervals) {
      const price = series(id, interval);
      const income = series(id, interval, { mode: "return" });
      assert.equal(income.priceUnit, "%");
      assert.equal(income.points[0].value, 0);
      assert.deepEqual(income.points.map(point => point.start), price.points.map(point => point.start));
      assert.ok(income.points.every(point => Number.isFinite(point.value) && !("close" in point)));
    }
  }
  assert.equal(series("A1", "1d", { mode: "return" }).points.at(-1).value, 4.85);
  assert.equal(series("ETHUSDT", "1d", { mode: "return" }).status, "invalid");
  assert.equal(series("B1", "1h", { mode: "return" }).status, "invalid");
});

test("отсутствие ряда, режима и неверный интервал различаются", () => {
  assert.equal(series("B1", "1M").status, "missing");
  assert.equal(series("B2", "1d").status, "missing");
  assert.equal(series("ошибка", "1d").status, "missing");
  assert.equal(series("A1", "1m").status, "invalid");
  assert.equal(series("A1", "1d", { mode: "split" }).status, "invalid");
  assert.equal(series("A1", "1d", { includeExtended: "false" }).status, "invalid");
  assert.equal(selectSeries({
    instrument: { ...instrument("A1"), modeId: "другой режим" },
    interval: "1d",
  }).status, "missing");
});
