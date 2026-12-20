"use strict";

const assert = require("node:assert/strict");
const test = require("node:test");
const { mount } = require("./view.js");

const normalize = html => html.replace(/[\u00a0\u202f]/g, " ");

function mountExample() {
  const form = Object.assign(new EventTarget(), {
    elements: { budget: { value: "10000" }, missingCoupon: { checked: false } },
  });
  const result = {
    innerHTML: "",
    replaceChildren() { this.innerHTML = ""; },
  };
  const status = { textContent: "" };
  const nodes = new Map([
    [".bonds-controls", form],
    ["[data-bonds-result]", result],
    ["[data-bonds-status]", status],
  ]);
  const outlet = { innerHTML: "", querySelector: selector => nodes.get(selector) };

  mount(outlet, { instrument: { id: "B1" } });
  return {
    controls: normalize(outlet.innerHTML),
    html: () => normalize(result.innerHTML),
    status: () => normalize(status.textContent),
    select: value => {
      form.elements.budget.value = value;
      form.dispatchEvent(new Event("change"));
    },
    setCouponUnknown: checked => {
      form.elements.missingCoupon.checked = checked;
      form.dispatchEvent(new Event("change"));
    },
  };
}

test("B1 открывается с бюджетом 10 000 ₽ и подтверждёнными выплатами", () => {
  const { controls, html, status } = mountExample();
  assert.match(controls, /Доступные бюджеты/);
  assert.match(controls, /value="10000" checked/);
  assert.match(controls, /value="999"/);
  assert.match(controls, /97 % · 970 ₽/);
  assert.match(controls, /11\.01\.2027/);
  assert.match(html(), /Количество бумаг<\/dt><dd>10<\/dd>/);
  assert.match(html(), /НКД<\/dt><dd>100 ₽<\/dd>/);
  assert.match(html(), /Комиссия<\/dt><dd>20 ₽<\/dd>/);
  assert.match(html(), /Всего затрат<\/dt><dd>9 820 ₽<\/dd>/);
  assert.match(html(), /Остаток бюджета<\/dt><dd>180 ₽<\/dd>/);
  assert.match(html(), /Всего поступлений<\/dt><dd>11 000 ₽<\/dd>/);
  assert.match(html(), /Прибыль за срок до налогов<\/dt>\s*<dd>\+1 180 ₽<\/dd>/);
  assert.match(html(), /Купон до расчётов<\/span><\/span><\/th>\s*<td>50 ₽<\/td>\s*<td>—<\/td>/);
  assert.match(html(), /10\.07\.2027<\/time><span>Купон<\/span><\/span><\/th>\s*<td>50 ₽<\/td>\s*<td>500 ₽<\/td>/);
  assert.match(html(), /10\.01\.2028<\/time><span>Купон<\/span><\/span><\/th>[\s\S]*10\.01\.2028<\/time><span>Погашение<\/span><\/span><\/th>/);
  assert.match(status(), /1 180 ₽/);
});

test("смена бюджета удаляет прежние суммы и восстанавливает их при возврате", () => {
  const { html, status, select } = mountExample();
  select("999");
  assert.match(html(), /Количество бумаг<\/dt><dd>0<\/dd>/);
  assert.match(html(), /Комиссия<\/dt><dd>0 ₽<\/dd>/);
  assert.match(html(), /Всего затрат<\/dt><dd>0 ₽<\/dd>/);
  assert.match(html(), /Остаток бюджета<\/dt><dd>999 ₽<\/dd>/);
  assert.match(html(), /Календарь выплат/);
  assert.doesNotMatch(html(), /1 180 ₽|11 000 ₽|500 ₽|10 000 ₽/);
  assert.match(status(), /Бюджета не хватает/);

  select("10000");
  assert.match(html(), /1 180 ₽/);
  assert.doesNotMatch(html(), /Бюджета не хватает/);
});

test("при неизвестном купоне остаются покупка и график, суммы за срок удалены", () => {
  const { html, status, select, setCouponUnknown } = mountExample();
  setCouponUnknown(true);
  assert.match(html(), /Всего затрат<\/dt><dd>9 820 ₽<\/dd>/);
  assert.match(html(), /10\.07\.2027<\/time><span>Купон<\/span><\/span><\/th>\s*<td>Неизвестно<\/td>\s*<td>—<\/td>/);
  assert.match(html(), /Точный итог недоступен/);
  assert.doesNotMatch(html(), /1 180 ₽|11 000 ₽|Всего поступлений/);
  assert.equal(status(), "Неизвестна сумма купона на 10.07.2027.");

  select("999");
  assert.match(status(), /Бюджета не хватает/);
  select("10000");
  assert.match(status(), /Неизвестна сумма купона/);
  setCouponUnknown(false);
  assert.match(html(), /1 180 ₽/);
  assert.doesNotMatch(html(), /Точный итог недоступен/);
});

test("непредусмотренный бюджет очищает результат", () => {
  const { html, status, select } = mountExample();
  select("20000");
  assert.equal(html(), "");
  assert.equal(status(), "Выберите один из доступных бюджетов.");
});

test("для других выпусков нет калькулятора или данных B1", () => {
  for (const id of ["B2", "B3"]) {
    const outlet = { innerHTML: "" };
    mount(outlet, { instrument: { id } });
    assert.match(outlet.innerHTML, /нет демонстрационных данных/);
    assert.doesNotMatch(outlet.innerHTML, /Доступные бюджеты|Календарь выплат/);
  }
});
