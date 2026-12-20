"use strict";

const assert = require("node:assert/strict");
const test = require("node:test");
const { join } = require("node:path");
const { setTimeout: delay } = require("node:timers/promises");
const { pathToFileURL } = require("node:url");
const { openBrowser } = require("./browser.js");

const entrypoint = pathToFileURL(join(__dirname, "..", "index.html")).href;
const outlet = "[data-section]";
const search = "#catalog-query";
const chart = ".chart-plot";
const company = "[data-target=company]";
const linkedBond = ".company-bond[data-bond=B1]";
const back = "[data-back]";
const budget = '[name=budget][value="999"]';
const coupon = "[name=missingCoupon]";
const results = "[data-bonds-result]";
const financePoint = '.company-point[aria-label^="Чистая прибыль, 2025"]';
const keys = { Tab: 9, Enter: 13, " ": 32, ArrowLeft: 37, ArrowDown: 40, End: 35 };

test("file://: поиск, график, отчётность и покупка в автономном Chrome", { timeout: 60000 }, async t => {
  const { send, evaluate, errors, requests } = await openBrowser(t);
  const node = selector => 'document.querySelector(' + JSON.stringify(selector) + ')';
  const property = (selector, key) => evaluate(node(selector) + '.' + key);
  const text = async selector => (await property(selector, "innerText")).replace(/\s+/gu, " ").trim();
  const active = selector => evaluate('document.activeElement.matches(' + JSON.stringify(selector) + ')');

  async function enterPage(url) {
    const { errorText } = await send("Page.navigate", { url });
    assert.equal(errorText, undefined);
    for (let attempt = 0; attempt < 50; attempt++) {
      if (await evaluate('location.href === ' + JSON.stringify(url) + ' && document.readyState === "complete"')) {
        await evaluate("document.fonts.ready.then(() => true)");
        assert.equal(await evaluate("navigator.onLine"), false);
        return;
      }
      await delay(50);
    }
    assert.fail("Страница не загрузилась: " + url);
  }

  async function click(selector, fraction = 0.5) {
    const coords = await evaluate('(() => {' +
      'const element = ' + node(selector) + ';' +
      'element.scrollIntoView({ block: "center" });' +
      'const box = element.getBoundingClientRect();' +
      'return { x: box.x + box.width * ' + fraction + ', y: box.y + box.height / 2 };' +
    '})()');
    for (const type of ["mousePressed", "mouseReleased"]) {
      await send("Input.dispatchMouseEvent", { type, button: "left", clickCount: 1, ...coords });
    }
  }

  async function key(value, modifiers = 0) {
    const text = value === "Enter" ? "\r" : value === " " ? " " : "";
    const windowsVirtualKeyCode = keys[value];
    await send("Input.dispatchKeyEvent", { type: "keyDown", key: value, windowsVirtualKeyCode, text, modifiers });
    await send("Input.dispatchKeyEvent", { type: "keyUp", key: value, windowsVirtualKeyCode, modifiers });
  }

  async function tabTo(selector, backwards = false) {
    for (let count = 0; count < 60; count++) {
      await key("Tab", backwards ? 8 : 0);
      if (await active(selector)) return;
    }
    assert.fail("Tab не дошёл до " + selector);
  }

  async function setQuery(value, withKeyboard = false) {
    if (withKeyboard) await tabTo(search);
    else await click(search);
    await send("Input.dispatchKeyEvent", { type: "keyDown", key: "a", windowsVirtualKeyCode: 65, modifiers: 2 });
    await send("Input.dispatchKeyEvent", { type: "keyUp", key: "a", windowsVirtualKeyCode: 65, modifiers: 2 });
    await send("Input.insertText", { text: value });
  }

  async function state(instrument, section) {
    assert.equal(await evaluate(node("[data-instrument]") + ".dataset.instrument"), instrument);
    assert.equal(await evaluate(node(outlet) + ".dataset.section"), section);
    assert.equal(await evaluate("document.documentElement.scrollWidth <= innerWidth"), true);
    assert.equal(await evaluate("Boolean(document.querySelector('.placeholder'))"), false);
  }

  async function daily(price, unit, volume, source, timeZone) {
    assert.equal(await text("[data-chart-value]"), price);
    assert.match(await text("[data-chart-unit]"), /^1d/);
    assert.ok((await text("[data-chart-unit]")).includes(unit));
    assert.equal(await text("[data-chart-metrics] div:last-child dd"), volume);
    assert.equal(await text("[data-chart-state]"), "Не завершена");
    assert.ok((await text("[data-chart-source]")).includes(source));
    const time = timeZone === "МСК" ? "15:25 МСК" : "12:25 UTC";
    assert.ok((await text("[data-chart-source]")).includes(time));
    assert.match(await text("[data-chart-source]"), /18\.02\.2025/);
    assert.match(await text("[data-chart-network]"), /сохранённая копия/);
  }

  async function finance(dividend) {
    assert.match(await text(".company-summary"), /150 млн ₽.*12 млн ₽/);
    assert.match(await text(".company-dividends"), new RegExp("Выплачено 18\\.06\\.2025 · Номинальные держатели " + dividend + " ₽ / акция"));
    assert.match(await text(".company-dividend-dates"), /Дата реестра 10\.06\.2025 · Срок выплаты до 30\.06\.2025/);
    assert.deepEqual(await evaluate(
      "Array.from(document.querySelectorAll('.company-bond'), link => link.dataset.bond)"
    ), ["B1"]);
  }

  async function fullPurchase() {
    assert.match(await text("[aria-labelledby=bonds-terms]"), /расчёты 11\.01\.2027.*Номинал 1 000 ₽ Чистая цена 97 % · 970 ₽ НКД на бумагу 10 ₽/);
    const value = await text(results);
    assert.match(value, /Количество бумаг 10 Чистая стоимость 9 700 ₽ НКД 100 ₽ Комиссия 20 ₽ Всего затрат 9 820 ₽ Остаток бюджета 180 ₽/);
    assert.match(value, /Прибыль за срок до налогов \+1 180 ₽.*Всего поступлений 11 000 ₽/);
    assert.match(value, /10\.01\.2027 Купон до расчётов 50 ₽ — 10\.07\.2027 Купон 50 ₽ 500 ₽ 10\.01\.2028 Купон 50 ₽ 500 ₽ 10\.01\.2028 Погашение 1 000 ₽ 10 000 ₽/);
    return value;
  }

  const version = await send("Browser.getVersion");
  for (const [width, height] of [[1280, 800], [1920, 1080]]) {
    await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
    await enterPage(entrypoint);
    assert.equal(await evaluate("innerWidth"), width);
    assert.equal(await evaluate("document.fonts.check('600 12px Montserrat')"), true);
    await state("A1", "charts");
    await setQuery("Орион");
    await click("[data-id=A1]");
    await daily("92 340,60 ₽", "₽ за бумагу", "8 712 шт.", "Демо-биржа", "МСК");
    const last = await text("[data-chart-time]");
    await click(chart, 0.15);
    assert.notEqual(await text("[data-chart-time]"), last);
    await key("End");
    assert.equal(await text("[data-chart-time]"), last);
    await click("[data-network]");
    assert.match(await text("[data-chart-network]"), /Сеть доступна · имитация/);
    assert.equal(await evaluate("navigator.onLine"), false);
    await click("[data-network]");
    assert.equal(await text("[data-chart-time]"), last);
    await click(company);
    await finance(3);
    await click("[data-mode=percent]");
    assert.match(await text(".company-summary"), /\+50%.*\+20%/);
    assert.equal(await text(".company-formula"), "(150 − 100) × 100 / 100 = +50%");
    await click('.company-point[aria-label^="Выручка, 2023"]');
    assert.match(await text(".company-summary"), /Выручка 0% Чистая прибыль 0%/);
    await click('.company-point[aria-label^="Выручка, 2024"]');
    assert.match(await text(".company-summary"), /\+20%.*−20%/);
    await click(financePoint);
    assert.equal(await text(".company-formula"), "(12 − 10) × 100 / 10 = +20%");
    assert.match(await text(".company-provenance"), /2025-v1.*20\.03\.2026.*NetIncome, 2025.*2023-v1.*20\.03\.2024.*NetIncome, 2023/);
    await click(".company-cutoff select");
    await key("ArrowDown");
    await key("Enter");
    assert.match(await text(outlet), /Отчётность за 2025 год отсутствует/);
    assert.doesNotMatch(await text(outlet), /2025-v1|\+50%/);
    await click(linkedBond);
    await state("B1", "bonds");
    const fromA1 = await fullPurchase();
    await click(budget);
    assert.match(await text(results), /Количество бумаг 0.*Всего затрат 0 ₽ Остаток бюджета 999 ₽/);
    assert.doesNotMatch(await text(results), /1 180 ₽|11 000 ₽/);
    await key("ArrowLeft");
    assert.equal(await fullPurchase(), fromA1);
    await tabTo(coupon);
    await key(" ");
    assert.match(await text(results), /Всего затрат 9 820 ₽.*Неизвестна сумма купона на 10\.07\.2027/);
    assert.match(await text(results), /10\.07\.2027 Купон Неизвестно —/);
    assert.doesNotMatch(await text(results), /1 180 ₽|11 000 ₽/);
    await click(coupon);
    assert.equal(await fullPurchase(), fromA1);
    await click("[data-target=charts]");
    await daily("97,25%", "% от номинала", "8 712 шт.", "Демо-биржа", "МСК");
    await click('[data-chart-interval="1M"]');
    assert.match(await text("[data-chart-empty]"), /Нет истории/);
    await click(back);
    await state("A1", "company");

    await setQuery("ORIONP", true);
    await key("Enter");
    await state("A2", "charts");
    await daily("884,80 ₽", "₽ за бумагу", "8 712 шт.", "Демо-биржа", "МСК");
    await tabTo(chart);
    await key("ArrowLeft");
    assert.match(await text("[data-chart-state]"), /Завершена/);
    await tabTo(company, true);
    await key("Enter");
    await finance(5);
    await tabTo("[data-mode=percent]");
    await key("Enter");
    await tabTo(financePoint);
    await key("Enter");
    assert.equal(await text(".company-formula"), "(12 − 10) × 100 / 10 = +20%");
    await tabTo(linkedBond);
    await key("Enter");
    await state("B1", "bonds");
    assert.equal(await fullPurchase(), fromA1);
    await tabTo(back, true);
    await key("Enter");
    await state("A2", "company");

    for (const [query, id, price, volume] of [
      ["BTC/USDT", "BTCUSDT", "96 283,40 USDT", "7,349375 BTC"],
      ["ETH/USDT", "ETHUSDT", "2 716,80 USDT", "7,349375 ETH"],
    ]) {
      await setQuery(query, true);
      await key("Enter");
      await state(id, "charts");
      await daily(price, "USDT за 1", volume, "Демо-спот", "UTC");
      assert.equal(await property("[data-chart-modes]", "hidden"), true);
      assert.equal(await property("[data-chart-sessions]", "hidden"), true);
    }
    await setQuery("неизвестный тикер");
    await key("Enter");
    assert.equal(await text("[data-summary]"), "Ничего не найдено");
    await state("ETHUSDT", "charts");

    await setQuery("B2");
    await key("Enter");
    await state("B2", "bonds");
    assert.match(await text(outlet), /нет демонстрационных данных/);
    assert.doesNotMatch(await text(outlet), /1 180 ₽/);

    await enterPage("about:blank");
    await enterPage(entrypoint + "#B1");
    await state("B1", "bonds");
    assert.equal(await property(back, "hidden"), true);
    assert.equal(await fullPurchase(), fromA1);
    t.diagnostic(version.product + ", " + width + "×" + height + ": пройдено");
    await enterPage("about:blank");
  }

  assert.ok(requests.includes(entrypoint));
  for (const section of ["charts", "company", "bonds"]) {
    assert.ok(requests.includes(new URL(section + "/view.js", entrypoint).href));
    assert.ok(requests.includes(new URL(section + "/view.css", entrypoint).href));
  }
  assert.deepEqual(requests.filter(url => !/^(?:file|data|about):/.test(url)), []);
  assert.deepEqual(errors, []);
  t.diagnostic("Проверено запросов страницы: " + requests.length);
});
