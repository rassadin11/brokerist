"use strict";

const brokeristRoot = document.querySelector("[data-brokerist]");
const initialInstrumentId = location.hash.slice(1);
BrokeristShell.mount(brokeristRoot, { initialId: initialInstrumentId || "A1" });
